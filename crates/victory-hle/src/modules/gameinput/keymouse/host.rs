//! The host's side, on a thread of its own with a message-only window: raw
//! input (`WM_INPUT`: mouse motion, and F7 and F8 as the keyboard's own
//! transitions), and every eight milliseconds a look at focus and the mouse
//! buttons ([`super::cursor`]). Not on the title's window: its thread pumps
//! messages once a frame or less, so motion would come late and in bursts;
//! and the swap chain's fallback window in `victory-gpu` cannot call in
//! here. Raw input is the mouse's own travel (relative, and unbounded while
//! the cursor is confined, under Wine too), not the cursor's, which stops
//! at the window's edge.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, MSG, RI_KEY_BREAK, WM_INPUT};
use windows_sys::core::w;

use super::cursor::Grip;
use super::{PARAMS, SHARED};

const TICK: Duration = Duration::from_millis(8);

/// Starts the thread; `stand_in` tells whether the stand-in pad is there.
/// With the mouse off it still runs, for F7: driving mode is the keyboard's
/// only right trigger.
pub(super) fn start(stand_in: impl Fn() -> bool + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("victory-mouse".into())
        .spawn(move || run(stand_in));
    if let Err(e) = spawned {
        tracing::warn!(%e, "no mouse thread: the mouse does nothing");
    }
}

/// The thread: never returns once its window is made.
pub(super) fn run(stand_in: impl Fn() -> bool) {
    let Some(window) = message_window() else {
        tracing::warn!("no mouse window: the mouse does nothing");
        return;
    };
    let device = |usage: u16| RAWINPUTDEVICE {
        usUsagePage: 0x01, // generic desktop
        usUsage: usage,
        // To our window whichever of our windows has focus; travel and
        // keys count only while one has.
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: window,
    };
    // The keyboard for F7 and F8 always, the mouse unless it is off.
    let devices = [device(0x06), device(0x02)];
    let count = if PARAMS.enabled { 2 } else { 1 };
    // SAFETY: `count` devices, of the size passed.
    if unsafe { RegisterRawInputDevices(devices.as_ptr(), count, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        tracing::warn!("no raw input: the mouse does not look, F7 and F8 do nothing");
    }
    let (mut grip, mut last) = (Grip::default(), Instant::now());
    let mut message = MSG::default();
    loop {
        // SAFETY: waits for this thread's messages, a tick at most.
        unsafe { wm::MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 8, wm::QS_ALLINPUT) };
        // SAFETY: this thread's messages, into `message`.
        while unsafe { wm::PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, wm::PM_REMOVE) }
            != 0
        {
            if message.message == WM_INPUT {
                input(message.lParam, &mut grip);
            }
            // SAFETY: as taken; the default procedure frees raw input.
            unsafe { wm::DispatchMessageW(&message) };
        }
        if last.elapsed() >= TICK {
            last = Instant::now();
            grip.tick(stand_in());
        }
    }
}

/// A message-only window of the system's `STATIC` class, whose procedure
/// hands `WM_INPUT` to the default one, which frees it.
fn message_window() -> Option<HWND> {
    let null = std::ptr::null_mut();
    // SAFETY: a message-only window owned by this thread.
    let hwnd = unsafe {
        wm::CreateWindowExW(
            0,
            w!("STATIC"),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            wm::HWND_MESSAGE,
            null,
            null,
            std::ptr::null(),
        )
    };
    (!hwnd.is_null()).then_some(hwnd)
}

/// One `WM_INPUT`: relative mouse travel, kept while the mouse is taken,
/// or a key.
fn input(lparam: LPARAM, grip: &mut Grip) {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: room for one input of `size` bytes.
    let got = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&raw mut raw).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if got == u32::MAX || got == 0 {
        return;
    }
    if raw.header.dwType == RIM_TYPEKEYBOARD {
        // SAFETY: a keyboard's input, as its header says.
        let key = unsafe { raw.data.keyboard };
        grip.key(key.VKey, u32::from(key.Flags) & RI_KEY_BREAK == 0);
        return;
    }
    if raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    // SAFETY: a mouse's input, as its header says.
    let mouse = unsafe { raw.data.mouse };
    // shortcut: absolute motion (tablets, remote desktops) does not look.
    if mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0
        && SHARED.captured.load(std::sync::atomic::Ordering::Relaxed)
    {
        SHARED.add(mouse.lLastX, mouse.lLastY);
    }
}
