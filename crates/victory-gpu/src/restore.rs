//! `VICTORY_COPY_RESTORE` (on by default; `0`: off): what the card's copies wrote
//! into a title texture is put back behind an upload from title memory that
//! was recorded into another list before them and reaches the queue after
//! them. An upload is recorded only while its texture is not one the host
//! copied into (`crate::texture::upload_from`), but runs when its list does,
//! and lists are recorded on several threads and sent in the title's order:
//! one recorded before the first copy and sent after it wrote the texture's
//! memory, another texture's bytes, over the decorations the title bakes and
//! copies there (runs xtx68: every destination that changed after its copy
//! had one). Here the copy that finds such an upload waiting copies the
//! texture whole into a keep of its own right behind it, and so do the later
//! copies into it with what they wrote, while one waits; when a list with
//! such an upload goes to the queue behind them, a small list right behind it
//! copies the keep back ([`behind`]). The same host copy throughout: no slot
//! is made again (`VICTORY_COPY_KEEPS` gave the texture a new one) and
//! nothing waits. `count` (builds with diagnostics; without, off): the
//! uploads that run over copies are counted, nothing is kept or put back.
//! Off with `VICTORY_COPY_KEEPS`. Lines start with `copy restore:`. (On
//! after 4 short runs and a long one, runs xtx96: no upload left over a
//! copy, the faces clean, where without it 3 short runs of 3, and a long
//! run on the same path, had a face in noise.)
//!
//! Not covered: uploads ahead on the copy queue (`VICTORY_UPLOAD_AHEAD`),
//! and what the upload's own list draws after it, which reads its bytes.

use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12CommandList;

use crate::host::HostList;
use crate::keeps::Upload;
use crate::object::This;
use crate::resource::HostTexture;

#[path = "restore_book.rs"]
mod book;
#[path = "restore_copy.rs"]
mod copy;
#[path = "restore_keep.rs"]
mod keep;
#[path = "restore_say.rs"]
mod say;

use book::{Book, Verdict};
pub(crate) use copy::copied;
use keep::Kept;

/// `VICTORY_COPY_RESTORE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    Count,
    Restore,
}

fn mode_of(switch: Option<&str>) -> Mode {
    match switch.map(str::trim) {
        Some("0") => Mode::Off,
        Some("count") if cfg!(feature = "diagnostics") => Mode::Count,
        Some("count") => Mode::Off,
        _ => Mode::Restore,
    }
}

pub(crate) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let asked = mode_of(std::env::var("VICTORY_COPY_RESTORE").ok().as_deref());
        let mode = if crate::keeps::on() { Mode::Off } else { asked };
        if asked != Mode::Off {
            tracing::info!(
                "copy restore: VICTORY_COPY_RESTORE {asked:?}, {mode:?} (off with VICTORY_COPY_KEEPS); uploads ahead not covered (VICTORY_UPLOAD_AHEAD on: {})",
                crate::texture::ahead::on()
            );
        }
        mode
    })
}

/// Whether uploads and copies are followed (counted, or put back).
pub(crate) fn on() -> bool {
    mode() != Mode::Off
}

/// Whether what copies wrote is put back.
pub(crate) fn restores() -> bool {
    mode() == Mode::Restore
}

static BOOK: Mutex<Option<Book<Kept>>> = Mutex::new(None);
/// What the list being submitted ran over, to be put back behind it.
static BACK: Mutex<Vec<keep::Back>> = Mutex::new(Vec::new());

fn with<R>(f: impl FnOnce(&mut Book<Kept>) -> R) -> R {
    f(BOOK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default))
}

/// A copy recorded meanwhile marked the texture of an upload as one the host
/// copied into ([`noted`]).
pub(crate) struct Yielded;

/// An upload of `resource` into its host copy `copy` is about to be recorded
/// into `list`: `keeps` (an upload `VICTORY_COPY_KEEPS` noted), or else noted
/// here until the list is submitted or reset. With the restore, `Err` if a
/// copy marked the texture meanwhile: that copy may have looked for uploads
/// before this one was noted, and keeps nothing to put back.
pub(crate) fn noted(keeps: Option<Upload>, list: &HostList, resource: This, copy: &Arc<HostTexture>) -> Result<Option<Upload>, Yielded> {
    if keeps.is_some() || !on() {
        return Ok(keeps);
    }
    let upload = crate::keeps::note(list, resource, Arc::as_ptr(copy) as usize);
    if restores() && crate::texture::host_wrote(resource as usize) {
        return Err(Yielded);
    }
    Ok(Some(upload))
}

/// An upload recorded into list `list` from title memory into host copy
/// `host` of `texture` reaches the queue: its list is being submitted.
pub(crate) fn upload_ran(texture: usize, host: usize, list: usize) {
    match with(|b| b.upload_ran(texture, host)) {
        Verdict::InTime => {}
        Verdict::OtherCopy => say::other_copy(texture, list),
        Verdict::Late { back: Some((kept, marks)), covered } if restores() => {
            let back = keep::Back::new(texture, list, kept, marks, covered);
            BACK.lock().unwrap_or_else(|e| e.into_inner()).push(back);
        }
        Verdict::Late { .. } => {
            let why = if restores() { "no keep, or none of it on the queue" } else { "counted only" };
            say::late(texture, list, say::Outcome::Left(why));
        }
    }
}

/// `left` uploads of `texture` are noted: with none, its keep goes.
pub(crate) fn unnoted(texture: usize, left: usize) {
    if on() && left == 0 {
        with(|b| b.disarm(texture));
    }
}

/// The title released `resource`.
pub(crate) fn forget(resource: usize) {
    if on() {
        with(|b| b.forget(resource));
    }
}

/// Under the submission lock, right after a list went into the submission:
/// the list that copies back what the uploads of that list ran over, to go
/// right behind it ([`crate::host::Host`] `submit`).
pub(crate) fn behind(host: &crate::host::Host) -> Option<ID3D12CommandList> {
    if !on() {
        return None;
    }
    say::now_and_then();
    let backs = std::mem::take(&mut *BACK.lock().unwrap_or_else(|e| e.into_inner()));
    if backs.is_empty() {
        return None;
    }
    keep::put_back(host, backs)
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
