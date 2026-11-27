//! One report file's writer: one at a time, with a buffer and room for the
//! stack's frames of its own, made at the start, so that a second crash
//! neither waits for the first nor writes over it (the file is appended to)
//! and nothing is allocated meanwhile.

use std::cell::UnsafeCell;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use super::file::ReportFile;
use super::text::{Sections, Sink};

const BUFFER: usize = 8192;

/// What one file's writer owns while it writes.
pub(super) struct Writer {
    busy: AtomicBool,
    text: UnsafeCell<[u8; BUFFER]>,
    frames: UnsafeCell<Vec<u64>>,
}

// SAFETY: `text` and `frames` are touched only by the holder of `busy`
// (and by `prepare`, before any report).
unsafe impl Sync for Writer {}

impl Writer {
    pub(super) const fn new() -> Self {
        Writer {
            busy: AtomicBool::new(false),
            text: UnsafeCell::new([0; BUFFER]),
            frames: UnsafeCell::new(Vec::new()),
        }
    }

    /// Makes room for the frames; once, at the start, before any report.
    pub(super) fn prepare(&self) {
        // SAFETY: nothing reports yet (see the type).
        unsafe { (*self.frames.get()).reserve(crate::crash::MAX_FRAMES) };
    }

    /// Appends `body` to the file at `path` (NUL-terminated UTF-16), unless
    /// another report of this file is being written: whether it was.
    pub(super) fn write(
        &self,
        path: &[u16],
        body: impl FnOnce(&mut dyn Sections, &mut Vec<u64>) -> fmt::Result,
    ) -> bool {
        if self.busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        let Some(file) = ReportFile::open(path) else {
            self.busy.store(false, Ordering::Release);
            return false;
        };
        // SAFETY: ours while `busy` is.
        let (text, frames) = unsafe { (&mut *self.text.get(), &mut *self.frames.get()) };
        {
            let mut out = |bytes: &[u8]| file.write(bytes);
            let mut sink = Sink::new(text, &mut out as &mut dyn FnMut(&[u8]));
            let _ = body(&mut sink, frames);
            sink.flush();
        }
        drop(file);
        // A writer that faulted above never gets here: later reports are left out.
        self.busy.store(false, Ordering::Release);
        true
    }
}
