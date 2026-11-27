//! Every other thread's stack, with its name and where it started: what a
//! hang's report is about, and the end of a crash's. Each thread is
//! suspended only while its context is read and unwound (`stacks::frames_of`,
//! which allocates nothing meanwhile).

use std::fmt::{self, Write};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use super::place::Where;
use crate::stacks::{frames_of, name_of, other_threads, start_of};

/// Threads listed at most.
const MOST: usize = 512;

/// Writes every thread's stack but the caller's.
pub(super) fn write(out: &mut dyn Write) -> fmt::Result {
    let ids = other_threads();
    writeln!(out, "{} threads besides the one reporting", ids.len())?;
    let access = THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION;
    for id in ids.into_iter().take(MOST) {
        // SAFETY: opens a thread of our own process.
        let thread = unsafe { OpenThread(access, 0, id) };
        if thread.is_null() {
            continue;
        }
        let (frames, (priority, base, _)) = frames_of(thread);
        let (name, start) = (name_of(thread), start_of(thread));
        // SAFETY: opened above.
        unsafe { CloseHandle(thread) };
        writeln!(
            out,
            "thread {id} \"{name}\" start {} priority {priority} (base {base})",
            Where(start)
        )?;
        for (i, pc) in frames.iter().enumerate() {
            writeln!(out, "  #{i:<2} {}", Where(*pc as usize))?;
        }
    }
    Ok(())
}
