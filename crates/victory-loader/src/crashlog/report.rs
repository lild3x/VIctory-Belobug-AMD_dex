//! The reports themselves, each through its file's [`Writer`].

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

use super::file;
use super::place::{self, Hex, Where};
use super::text::{self, Kind, Sections};
use super::threads;
use super::writer::Writer;

const ACCESS_VIOLATION: u32 = 0xC000_0005;
const STACK_OVERFLOW: u32 = 0xC000_00FD;
const CPP_EXCEPTION: u32 = 0xE06D_7363;

pub(super) static CRASH: Writer = Writer::new();
pub(super) static HANG: Writer = Writer::new();
/// Hang reports written so far.
static HANGS: AtomicU32 = AtomicU32::new(0);

fn thread() -> u32 {
    // SAFETY: a plain query.
    unsafe { GetCurrentThreadId() }
}

/// Appends to `crash-<pid>.txt`, when reports go to a folder.
fn crash(body: impl FnOnce(&mut dyn Sections, &mut Vec<u64>) -> fmt::Result) -> bool {
    match super::SETUP.get() {
        Some(setup) if setup.dir.is_some() => CRASH.write(&setup.crash, body),
        _ => false,
    }
}

/// What every report ends with: the last calls (every thread's in full
/// with `full`), the card, the title's last words.
fn tail(out: &mut dyn Sections, thread: u32, full: bool) -> fmt::Result {
    if let Some(calls) = super::CALLS.get() {
        out.section("calls")?;
        calls(out, thread, full)?;
    }
    if let Some(card) = super::CARD.get() {
        out.section("card")?;
        card(out)?;
    }
    out.section("title")?;
    out.write_str(&crate::crash::title_output())?;
    out.section("variables")?;
    out.write_str(super::SETUP.get().map_or("", |s| s.variables.as_str()))
}

/// The report of an exception nobody handled.
///
/// # Safety
/// `info` comes from the system, for an exception being dispatched.
pub(crate) unsafe fn exception(info: *const EXCEPTION_POINTERS) {
    // SAFETY: the caller's.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &*(*info).ContextRecord) };
    let (code, at, p) = (
        record.ExceptionCode as u32,
        record.ExceptionAddress as usize,
        record.ExceptionInformation,
    );
    let me = thread();
    crash(|out, frames| {
        let fields: [(&str, &dyn fmt::Display); 2] =
            [("code", &Hex(code.into())), ("at", &Where(at))];
        text::header(
            out,
            Kind::Exception,
            std::process::id(),
            me,
            place::since_start_ms(),
            &fields,
        )?;
        out.section("what")?;
        write!(out, "{} {code:#010x}", text::exception_name(code))?;
        if code == ACCESS_VIOLATION && record.NumberParameters >= 2 {
            place::access(out, p[0], p[1])?;
        }
        if code == CPP_EXCEPTION && record.NumberParameters >= 3 {
            write!(
                out,
                " (object {:#x}, throw info {:#x}: the layer's log names the type)",
                p[1], p[2]
            )?;
        }
        out.section("where")?;
        writeln!(out, "{} (rip {:#x})", Where(at), context.Rip)?;
        out.write_str("code there: ")?;
        place::code_bytes(out, at)?;
        out.section("registers")?;
        place::registers(out, context)?;
        if code == STACK_OVERFLOW {
            return out
                .write_str("\n(a stack overflow: no stack walk nor calls, for want of stack)\n");
        }
        out.section("stack")?;
        place::stack(out, context, frames)?;
        tail(out, me, false)?;
        out.section("threads")?;
        threads::write(out)
    });
}

/// The report of a panic of ours.
pub(crate) fn panic(info: &std::panic::PanicHookInfo<'_>) {
    let me = thread();
    let current = std::thread::current();
    let name = current.name().unwrap_or("?");
    crash(|out, frames| {
        let fields: [(&str, &dyn fmt::Display); 1] = [("thread_name", &name)];
        text::header(
            out,
            Kind::Panic,
            std::process::id(),
            me,
            place::since_start_ms(),
            &fields,
        )?;
        out.section("what")?;
        writeln!(out, "panic on thread {me} \"{name}\": {info}")?;
        out.section("stack")?;
        place::own_stack(out, frames)?;
        tail(out, me, false)
    });
}

/// Writes `crash-<pid>.txt` for a failure that is not an exception (a
/// lost card, a guard that ends the run): `what`, the calling thread's
/// stack, every thread's last calls, the card. Where the report is, if written.
pub fn fatal(kind: Kind, what: &str) -> Option<PathBuf> {
    let me = thread();
    let written = crash(|out, frames| {
        text::header(
            out,
            kind,
            std::process::id(),
            me,
            place::since_start_ms(),
            &[],
        )?;
        out.section("what")?;
        writeln!(out, "{what}")?;
        out.section("stack")?;
        place::own_stack(out, frames)?;
        tail(out, me, true)?;
        out.section("threads")?;
        threads::write(out)
    });
    let name = text::report_name(kind, std::process::id(), 0);
    written
        .then(|| super::dir().map(|d| d.join(name)))
        .flatten()
}

/// Adds a section to `crash-<pid>.txt` (what took longer to learn than the
/// report could wait for): whether it was written.
pub fn append(section: &str, body: &str) -> bool {
    crash(|out, _| {
        out.section(section)?;
        out.write_str(body)?;
        out.write_char('\n')
    })
}

/// Writes `hang-<pid>-<n>.txt`: `what`, every thread's stack and last
/// calls, the card. The run goes on. Where the report is, if written.
pub fn hang(what: &str) -> Option<PathBuf> {
    let n = HANGS.fetch_add(1, Ordering::Relaxed) + 1;
    let path = super::dir()?.join(text::report_name(Kind::Hang, std::process::id(), n));
    let me = thread();
    let written = HANG.write(&file::wide(&path), |out, _| {
        let fields: [(&str, &dyn fmt::Display); 1] = [("n", &n)];
        text::header(
            out,
            Kind::Hang,
            std::process::id(),
            me,
            place::since_start_ms(),
            &fields,
        )?;
        out.section("what")?;
        writeln!(out, "{what}")?;
        out.section("threads")?;
        threads::write(out)?;
        tail(out, me, true)
    });
    written.then_some(path)
}
