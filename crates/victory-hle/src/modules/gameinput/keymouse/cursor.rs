//! The capture on the host: each look reads focus, F7, F8 and the mouse
//! buttons, steps [`Capture`] and applies it. The cursor is confined to the
//! focused window's client area (`ClipCursor`, which works from any thread;
//! Wine hands it to the window's thread) and hidden there by the title
//! window's procedure ([`hides_cursor`]), since a cursor is set per thread.

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_F7, VK_F8, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, HTCLIENT, WM_SETCURSOR};

use super::{PARAMS, SHARED};
use super::capture::{Capture, Presses, Seen};
use super::layout::{MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT};

/// For the title window's procedure: true when it hid the cursor for this
/// message (`WM_SETCURSOR` over the client area while the mouse is taken),
/// which then needs no other handling.
pub(crate) fn hides_cursor(message: u32, lparam: LPARAM) -> bool {
    static HIDDEN: AtomicBool = AtomicBool::new(false);
    if message != WM_SETCURSOR || (lparam & 0xFFFF) as u32 != HTCLIENT {
        return false;
    }
    if !SHARED.captured.load(Relaxed) {
        // The arrow back once let go: a class with no cursor of its own
        // would keep ours, none. The procedure may set its own after.
        if HIDDEN.swap(false, Relaxed) {
            // SAFETY: the system's arrow, on the window's own thread.
            unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW)) };
        }
        return false;
    }
    HIDDEN.store(true, Relaxed);
    // SAFETY: no cursor, on the window's own thread (its procedure).
    unsafe { wm::SetCursor(std::ptr::null_mut()) };
    true
}

/// Asking again this often while the cursor is outside the confinement.
const RETRY: Duration = Duration::from_millis(250);

/// The capture, F7 and F8 pressed, whether we confined the cursor, and
/// when we last asked.
#[derive(Default)]
pub(super) struct Grip {
    capture: Capture,
    presses: Presses,
    clipped: bool,
    asked: Option<Instant>,
}

impl Grip {
    /// A key went down or up (raw input).
    pub(super) fn key(&mut self, vk: u16, down: bool) {
        match vk {
            VK_F7 => self.presses.key(0, down),
            VK_F8 => self.presses.key(1, down),
            _ => {}
        }
    }

    /// One look; `stand_in`: the stand-in pad is there.
    pub(super) fn tick(&mut self, stand_in: bool) {
        let window = our_foreground();
        // SAFETY: a plain query.
        let down = |vk: u16| window.is_some() && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
        let buttons = [
            (VK_LBUTTON, MOUSE_LEFT),
            (VK_RBUTTON, MOUSE_RIGHT),
            (VK_MBUTTON, MOUSE_MIDDLE),
        ]
        .iter()
        .filter(|(vk, _)| down(*vk))
        .fold(0, |all, (_, bit)| all | bit);
        let [f7, f8] = self.presses.take();
        let (moving, outside_held) = window.map_or((false, false), |w| (in_move_or_menu(w), buttons != 0 && cursor_outside(w)));
        let seen = Seen {
            enabled: PARAMS.enabled,
            stand_in,
            focused: window.is_some(),
            f7,
            f8,
            buttons,
            moving,
            outside_held,
        };
        let out = self.capture.step(&seen);
        SHARED.buttons.store(out.buttons, Relaxed);
        SHARED.captured.store(out.captured, Relaxed);
        if let Some(on) = out.drive {
            SHARED.drive.store(on, Relaxed);
            tracing::info!(on, "driving mode (F7): W also presses RT, S also LT");
        }
        if out.changed {
            tracing::info!(
                captured = out.captured,
                "mouse (F8 lets it go and takes it again)"
            );
            if !out.captured {
                SHARED.let_go();
            }
        }
        self.confine(window.filter(|_| out.captured));
    }
}

/// The foreground window, if it is one of ours.
fn our_foreground() -> Option<HWND> {
    let mut process = 0;
    // SAFETY: plain queries; a null window gives process 0.
    unsafe {
        let window = wm::GetForegroundWindow();
        wm::GetWindowThreadProcessId(window, &mut process);
        (!window.is_null() && process == GetCurrentProcessId()).then_some(window)
    }
}

/// Whether `window`'s thread is in the system's loop that moves or sizes a
/// window, or in one of its menus (the title bar's): asked of the system,
/// from any thread.
fn in_move_or_menu(window: HWND) -> bool {
    let mut gui = wm::GUITHREADINFO { cbSize: size_of::<wm::GUITHREADINFO>() as u32, ..Default::default() };
    let modal = wm::GUI_INMOVESIZE | wm::GUI_INMENUMODE | wm::GUI_SYSTEMMENUMODE | wm::GUI_POPUPMENUMODE;
    // SAFETY: plain queries into our structure.
    unsafe {
        let thread = wm::GetWindowThreadProcessId(window, std::ptr::null_mut());
        wm::GetGUIThreadInfo(thread, &mut gui) != 0 && gui.flags & modal != 0
    }
}

/// Whether the cursor is outside `window`'s client area (or the window has
/// none): over its title bar or a border, say.
fn cursor_outside(window: HWND) -> bool {
    look_at(window).is_none_or(|(area, _, at)| !((area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)))
}

impl Grip {
    /// Confines the cursor to `window`'s client area, or frees it if we
    /// confined it and there is no window.
    fn confine(&mut self, window: Option<HWND>) {
        let Some(window) = window else {
            if std::mem::take(&mut self.clipped) {
                // SAFETY: frees the cursor.
                unsafe { wm::ClipCursor(std::ptr::null()) };
            }
            return;
        };
        let Some((area, now, at)) = look_at(window) else {
            return;
        };
        let inside = (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y);
        // Again when it differs (the window moved, or the host freed it),
        // and while the cursor is out: Wine confines it only once the
        // window has the X server's focus, which can come later than ours.
        let late = !inside && self.asked.is_none_or(|t| t.elapsed() >= RETRY);
        if late || (now.left, now.top, now.right, now.bottom) != (area.left, area.top, area.right, area.bottom) {
            // SAFETY: a rectangle in screen coordinates.
            unsafe { wm::ClipCursor(&area) };
            self.asked = Some(Instant::now());
        }
        self.clipped = true;
    }
}

/// `window`'s client area, the confinement and the cursor, all on screen;
/// none for a window with no area (minimised).
fn look_at(window: HWND) -> Option<(RECT, RECT, POINT)> {
    let mut info = wm::WINDOWINFO { cbSize: size_of::<wm::WINDOWINFO>() as u32, ..Default::default() };
    let (mut clip, mut at) = (RECT::default(), POINT::default());
    // SAFETY: plain queries into our structures.
    let known = unsafe {
        wm::GetWindowInfo(window, &mut info) != 0 && wm::GetClipCursor(&mut clip) != 0 && wm::GetCursorPos(&mut at) != 0
    };
    let area = info.rcClient;
    (known && area.right > area.left && area.bottom > area.top).then_some((area, clip, at))
}
