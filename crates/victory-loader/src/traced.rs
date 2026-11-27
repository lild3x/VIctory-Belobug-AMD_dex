//! The title's calls into our modules, noted as they happen. Each import
//! bound to a function of ours (`Provenance::Hle`) is bound instead to a
//! stub that saves the argument registers, hands the recorder the import's
//! number and the first three integer arguments, restores them and jumps
//! on: the title's return address stays, so the function returns straight
//! to the title and a crash in it unwinds as before. The recorder is the
//! runtime's ([`set_recorder`], the layer's last calls); names are looked
//! up only for a report ([`import_name`]). Data imports (an id the title
//! reads) keep their address. Only with `VICTORY_CALLS_TITLE=1` (and the
//! reports not off, `VICTORY_CRASH_LOG=0`): otherwise every import is bound
//! straight, as before.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{OnceLock, RwLock};

use anyhow::Result;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};

use crate::thunks::ThunkBlock;

/// The recorder: the import's number and the call's `rcx`, `rdx`, `r8`.
pub type Recorder = extern "system" fn(u32, u64, u64, u64);

extern "system" fn nothing(_: u32, _: u64, _: u64, _: u64) {}

/// What every stub calls through (never null once a stub exists).
static RECORDER: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// `dll!function` of every import traced, by number.
static NAMES: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

/// Sets what the stubs hand each call to.
pub fn set_recorder(recorder: Recorder) {
    RECORDER.store(recorder as *mut (), Ordering::Release);
}

/// `dll!function` of the import numbered `index`; `None` while the table
/// is being written (a report does not wait for it).
pub fn import_name(index: u32) -> Option<&'static str> {
    NAMES.try_read().ok()?.get(index as usize).copied()
}

/// Whether the title's calls into our modules are noted
/// (`VICTORY_CALLS_TITLE=1`, with the reports on).
pub fn on() -> bool {
    use crate::crashlog::text::{switched_on, title_calls_on};
    static ON: OnceLock<bool> = OnceLock::new();
    let var = |name| std::env::var(name).ok();
    *ON.get_or_init(|| {
        title_calls_on(var("VICTORY_CALLS_TITLE").as_deref())
            && switched_on(var("VICTORY_CRASH_LOG").as_deref())
    })
}

/// Whether `address` is in executable memory (a function, not data).
fn is_code(address: usize) -> bool {
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: reads the address space's bookkeeping, not `address` itself.
    let n = unsafe { VirtualQuery(address as *const _, &mut info, size_of_val(&info)) };
    n != 0 && info.State == MEM_COMMIT && info.Protect & 0xF0 != 0
}

/// Bytes of one stub.
const STUB: usize = 112;

/// The stub of import `index`, going on to `target`. At the entry `rsp` is
/// 8 past a 16-byte boundary; after four pushes and 0x68 it is on one, as
/// the call wants: 0x20 of shadow space, then `xmm0`-`xmm3` (float arguments).
fn stub(index: u32, target: usize) -> Vec<u8> {
    let mut code = vec![0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x48, 0x83, 0xEC, 0x68];
    for modrm in [0x44, 0x4C, 0x54, 0x5C] {
        // movdqu [rsp+0x20+16*n], xmmn
        code.extend([0xF3, 0x0F, 0x7F, modrm, 0x24, 0x20 + (modrm - 0x44) * 2]);
    }
    // mov r9, r8; mov r8, rdx; mov rdx, rcx; mov ecx, index
    code.extend([0x4D, 0x89, 0xC1, 0x49, 0x89, 0xD0, 0x48, 0x89, 0xCA, 0xB9]);
    code.extend(index.to_le_bytes());
    // mov rax, &RECORDER; call [rax]
    code.extend([0x48, 0xB8]);
    code.extend((&raw const RECORDER as u64).to_le_bytes());
    code.extend([0xFF, 0x10]);
    for modrm in [0x44, 0x4C, 0x54, 0x5C] {
        // movdqu xmmn, [rsp+0x20+16*n]
        code.extend([0xF3, 0x0F, 0x6F, modrm, 0x24, 0x20 + (modrm - 0x44) * 2]);
    }
    // add rsp, 0x68; pop r9; pop r8; pop rdx; pop rcx; mov rax, target; jmp rax
    code.extend([
        0x48, 0x83, 0xC4, 0x68, 0x41, 0x59, 0x41, 0x58, 0x5A, 0x59, 0x48, 0xB8,
    ]);
    code.extend((target as u64).to_le_bytes());
    code.extend([0xFF, 0xE0]);
    code.resize(STUB, 0xCC);
    code
}

/// With [`on`], binds each of `ours` (a place in `slots`, and its
/// `dll!function`) that is code to a stub of its own instead.
pub(crate) fn wrap(slots: &mut [(u32, usize)], ours: Vec<(usize, String)>) -> Result<()> {
    bind(on(), slots, ours)
}

/// [`wrap`], noting the calls or not as `noted` says.
fn bind(noted: bool, slots: &mut [(u32, usize)], ours: Vec<(usize, String)>) -> Result<()> {
    let ours: Vec<_> = ours
        .into_iter()
        .filter(|&(at, _)| is_code(slots[at].1))
        .collect();
    if ours.is_empty() {
        return Ok(());
    }
    if !noted {
        tracing::info!(
            imports = ours.len(),
            "title calls not kept: imports of our modules bound straight (VICTORY_CALLS_TITLE=1 keeps them)"
        );
        return Ok(());
    }
    tracing::info!(
        imports = ours.len(),
        "title calls kept (VICTORY_CALLS_TITLE=1): imports of our modules bound through stubs"
    );
    let _ = RECORDER.compare_exchange(
        std::ptr::null_mut(),
        nothing as *mut (),
        Ordering::AcqRel,
        Ordering::Acquire,
    );
    let mut block = ThunkBlock::with_room(ours.len() * STUB)?;
    let mut names = NAMES.write().unwrap_or_else(|e| e.into_inner());
    for (at, name) in ours {
        let index = names.len() as u32;
        slots[at].1 = block.emit_code(&stub(index, slots[at].1))?;
        names.push(Box::leak(name.into_boxed_str()));
    }
    block.seal()
}

#[cfg(test)]
#[path = "traced_tests.rs"]
mod tests;
