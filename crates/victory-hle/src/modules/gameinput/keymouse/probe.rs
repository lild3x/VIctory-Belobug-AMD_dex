//! A live check under Wine, by hand: `cargo xwin test` builds it, and
//! `victory_hle-*.exe --ignored --nocapture mouse_probe` opens a window that
//! takes the mouse as the title's does and prints, ten times a second, what
//! a title reading every 100 ms would get. Drive it with `xdotool` on a
//! display of its own (`Xvfb`), never the player's.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;
use windows_sys::core::w;

use super::super::lock;
use super::{PARAMS, SHARED, host};
use crate::modules::lifecycle;

/// A window made as the title makes its own, so our procedure is in front.
fn window() -> HWND {
    let style = wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE;
    let null = std::ptr::null_mut();
    let hwnd = lifecycle::CreateWindowExW(
        0,
        w!("STATIC"),
        w!("mouse probe"),
        style,
        100,
        100,
        640,
        400,
        null,
        null,
        null,
        std::ptr::null(),
    );
    // SAFETY: our window.
    unsafe { wm::SetForegroundWindow(hwnd) };
    hwnd
}

fn pump() {
    let mut message = wm::MSG::default();
    // SAFETY: this thread's messages.
    while unsafe { wm::PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, wm::PM_REMOVE) } != 0
    {
        // SAFETY: as taken.
        unsafe { wm::DispatchMessageW(&message) };
    }
}

fn line(start: Instant) -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let moved = SHARED.take_moved();
    let now = start.elapsed().as_micros() as u64;
    let look = lock(&SHARED.view).look.take(moved, now, &PARAMS);
    let (mut clip, mut at) = (RECT::default(), POINT::default());
    // SAFETY: plain queries into our structures.
    unsafe { (wm::GetClipCursor(&mut clip), wm::GetCursorPos(&mut at)) };
    format!(
        "t={:5}ms captured={} buttons={} drive={} moved={moved:?} look=[{:+.3},{:+.3}] clip=({},{})-({},{}) cursor=({},{})",
        now / 1000,
        SHARED.captured.load(Relaxed) as u8,
        SHARED.buttons.load(Relaxed),
        SHARED.drive.load(Relaxed) as u8,
        look[0],
        look[1],
        clip.left,
        clip.top,
        clip.right,
        clip.bottom,
        at.x,
        at.y,
    )
}

#[test]
#[ignore = "opens a window and takes the mouse; run by hand on a display of its own"]
fn mouse_probe() {
    // How often the window's thread takes its messages: a title may do it
    // once a frame.
    let pump_every = std::env::var("PROBE_PUMP_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    let seconds = std::env::var("PROBE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let _window = window();
    std::thread::spawn(|| host::run(|| true));
    let start = Instant::now();
    let mut next = start;
    while start.elapsed() < Duration::from_secs(seconds) {
        pump();
        if Instant::now() >= next {
            println!("{}", line(start));
            next += Duration::from_millis(100);
        }
        std::thread::sleep(Duration::from_millis(pump_every));
    }
}
