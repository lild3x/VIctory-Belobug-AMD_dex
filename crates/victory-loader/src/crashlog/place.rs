//! Where a crash happened, written without the heap: modules and offsets,
//! registers, the code at the address, the stack.

use std::fmt::{self, Write};

use windows_sys::Win32::Foundation::{FILETIME, HMODULE};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, RtlCaptureContext};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_GUARD, VirtualQuery,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadStackLimits, GetProcessTimes,
};

/// An address as `module+0xoffset`, or bare outside any module.
pub(super) struct Where(pub(super) usize);

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut module: HMODULE = std::ptr::null_mut();
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        // SAFETY: looks up the module holding the address; no reference taken.
        if unsafe { GetModuleHandleExW(flags, self.0 as *const u16, &mut module) } == 0 {
            return write!(f, "{:#x}", self.0);
        }
        let mut path = [0u16; 260];
        // SAFETY: a loaded module; the buffer's length is passed.
        let len =
            unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
        let path = &path[..len.min(path.len())];
        let name = path
            .rsplit(|&c| c == u16::from(b'\\'))
            .next()
            .unwrap_or(path);
        for c in char::decode_utf16(name.iter().copied()) {
            f.write_char(c.unwrap_or('?'))?;
        }
        write!(f, "+{:#x}", self.0 - module as usize)
    }
}

/// A number as `0x…`.
pub(super) struct Hex(pub(super) u64);

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

/// The general registers of `c`.
pub(super) fn registers(out: &mut dyn Write, c: &CONTEXT) -> fmt::Result {
    writeln!(
        out,
        "rip {:#018x}  rsp {:#018x}  rbp {:#018x}  eflags {:#x}",
        c.Rip, c.Rsp, c.Rbp, c.EFlags
    )?;
    writeln!(
        out,
        "rax {:#018x}  rbx {:#018x}  rcx {:#018x}  rdx {:#018x}",
        c.Rax, c.Rbx, c.Rcx, c.Rdx
    )?;
    writeln!(
        out,
        "rsi {:#018x}  rdi {:#018x}  r8  {:#018x}  r9  {:#018x}",
        c.Rsi, c.Rdi, c.R8, c.R9
    )?;
    writeln!(
        out,
        "r10 {:#018x}  r11 {:#018x}  r12 {:#018x}  r13 {:#018x}",
        c.R10, c.R11, c.R12, c.R13
    )?;
    writeln!(out, "r14 {:#018x}  r15 {:#018x}", c.R14, c.R15)
}

/// Whether the page holding `at` can be read without a fault.
fn readable(at: usize) -> bool {
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: reads the address space's bookkeeping, not `at` itself.
    let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
    // Readable protections: everything but no-access, execute-only and guard pages.
    n != 0 && info.State == MEM_COMMIT && info.Protect & 0xEE != 0 && info.Protect & 0x101 == 0
}

/// The code bytes at `at` (16, none past its page), if they can be read.
pub(super) fn code_bytes(out: &mut dyn Write, at: usize) -> fmt::Result {
    if !readable(at) {
        return out.write_str("(not readable)\n");
    }
    let n = (0x1000 - (at & 0xfff)).min(16);
    for i in 0..n {
        // SAFETY: inside a page found readable just above.
        write!(out, "{:02x} ", unsafe {
            ((at + i) as *const u8).read_volatile()
        })?;
    }
    out.write_char('\n')
}

/// What an access violation's parameters say: the access and the address,
/// and what is mapped there.
pub(super) fn access(out: &mut dyn Write, kind: usize, address: usize) -> fmt::Result {
    let access = match kind {
        0 => "read",
        1 => "write",
        _ => "execute",
    };
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: reads the address space's bookkeeping, not `address` itself.
    let n = unsafe { VirtualQuery(address as *const _, &mut info, size_of_val(&info)) };
    let there = match (n, info.State) {
        (0, _) => "outside the address space",
        (_, MEM_FREE) => "nothing mapped there",
        (_, MEM_RESERVE) => "reserved, never committed",
        _ if info.Protect & PAGE_GUARD != 0 => "a guard page",
        _ => "committed memory the access is not allowed to",
    };
    write!(out, " ({access} {address:#x}: {there})")
}

/// The frames of the calling thread's `context`, from its instruction up,
/// unwound into `frames` (made beforehand with room for all of them, so
/// that nothing is allocated here).
pub(super) fn stack(out: &mut dyn Write, context: &CONTEXT, frames: &mut Vec<u64>) -> fmt::Result {
    let (mut low, mut high) = (0, 0);
    // SAFETY: writes the calling thread's stack bounds.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    frames.clear();
    crate::crash::unwind_into(*context, low, high, frames);
    for (i, pc) in frames.iter().enumerate() {
        writeln!(out, "#{i:<2} {}", Where(*pc as usize))?;
    }
    Ok(())
}

/// The calling thread's own frames (a panic, a failure of ours).
pub(super) fn own_stack(out: &mut dyn Write, frames: &mut Vec<u64>) -> fmt::Result {
    // SAFETY: a zeroed CONTEXT is valid; the capture wants it 16-byte aligned.
    let mut context = crate::crash::Aligned16(unsafe { std::mem::zeroed() });
    // SAFETY: fills our context with this thread's registers.
    unsafe { RtlCaptureContext(&mut context.0) };
    stack(out, &context.0, frames)
}

/// Milliseconds since the process was made.
pub(super) fn since_start_ms() -> u64 {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut times = [zero; 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: our own process; four FILETIMEs of ours.
    if unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) } == 0 {
        return 0;
    }
    let created = u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime);
    // FILETIME counts 100 ns from 1601, the Unix epoch is 11,644,473,600 s after.
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let now = unix.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    now.saturating_sub(created) / 10_000
}
