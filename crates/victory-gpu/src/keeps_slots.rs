//! After a texture got a new host copy ([`super`]): once the copy's list
//! has run, and again 8 frames on, which slots of the shader-visible heaps
//! hold its old host copy and which its new one, the title's (below a
//! heap's count) apart from the dynamic ones (a line, `copy keeps: slots`).
//! With `VICTORY_COPY_KEEPS=2` the title's still on the old one when the
//! list has run are made again from their view, as the placed ones are.
//! A thread of its own looks: a look at every slot takes milliseconds.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use crate::descriptor::host::Census;
use crate::host::HostList;

/// Frames after the replacement of the second look.
const AFTER: u64 = 8;
/// A watch whose list has not run by then is said as it is.
const GIVE_UP: Duration = Duration::from_secs(20);

/// Held by a look and by the release of a replaced texture: a slot is not
/// made again from a texture the title is releasing.
pub(super) static LOOKING: Mutex<()> = Mutex::new(());
/// The replaced textures not released since, with the frame of their last
/// replacement.
pub(super) static LIVE: Mutex<BTreeMap<usize, u64>> = Mutex::new(BTreeMap::new());
static WATCHES: Mutex<Vec<Watch>> = Mutex::new(Vec::new());

pub(super) fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A replacement looked at: the texture, its old host texture (held, so
/// that its address names no other meanwhile) and its new one's address,
/// the frame, the submission the copy's list was in (`u64::MAX`: not yet),
/// and what the look when the list had run found.
struct Watch {
    texture: usize,
    old: Option<ID3D12Resource>,
    new: usize,
    frame: u64,
    after: Arc<AtomicU64>,
    at_run: Option<Census>,
    began: Instant,
}

/// What is due for a watch: nothing yet, the look once its list has run, or
/// the line.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Due {
    Wait,
    Ran,
    Line,
}

/// [`Due`] for a watch of `frame` whose list was in submission `after`
/// (`u64::MAX`: not submitted yet), with `finished` submissions done, at
/// frame `now`; `looked`: the look at the run was made; `late`: waited too
/// long.
pub(super) fn due(
    after: u64,
    finished: u64,
    looked: bool,
    frame: u64,
    now: u64,
    late: bool,
) -> Due {
    let ran = after != u64::MAX && after <= finished;
    if ran && !looked {
        Due::Ran
    } else if (looked && now >= frame + AFTER) || late {
        Due::Line
    } else {
        Due::Wait
    }
}

/// `texture` got the host texture at `new` in place of `old` in `list`.
pub(super) fn watch(list: &HostList, texture: usize, old: ID3D12Resource, new: usize) {
    let frame = crate::frame::current();
    lock(&LIVE).insert(texture, frame);
    let after = Arc::new(AtomicU64::new(u64::MAX));
    let at = after.clone();
    list.defer_host(move || at.store(crate::host::submissions().0, Relaxed));
    let began = Instant::now();
    let w = Watch {
        texture,
        old: Some(old),
        new,
        frame,
        after,
        at_run: None,
        began,
    };
    lock(&WATCHES).push(w);
    looker();
}

/// Starts the thread that looks, once.
fn looker() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let made = std::thread::Builder::new()
            .name("copy keeps slots".into())
            .spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_millis(20));
                    round();
                }
            });
        if made.is_err() {
            tracing::warn!("copy keeps: no thread to look at slots; no copy keeps: slots lines");
        }
    });
}

/// The watches that are due, looked at.
fn round() {
    let (finished, now) = (crate::host::submissions().1, crate::frame::current());
    let state = |w: &Watch| {
        let late = w.began.elapsed() >= GIVE_UP;
        due(
            w.after.load(Relaxed),
            finished,
            w.at_run.is_some(),
            w.frame,
            now,
            late,
        )
    };
    let (ready, wait): (Vec<Watch>, Vec<Watch>) = std::mem::take(&mut *lock(&WATCHES))
        .into_iter()
        .partition(|w| state(w) != Due::Wait);
    lock(&WATCHES).extend(wait);
    for mut w in ready {
        if state(&w) == Due::Ran {
            w.at_run = Some(look(&w, super::mode() == 2));
            lock(&WATCHES).push(w);
        } else {
            line(&w);
            if let Some(old) = w.old.take() {
                crate::host::retire_resource(old);
            }
        }
    }
}

/// The slots of every heap holding `w`'s old or new host texture; with
/// `remake`, the title's on the old one made again if the texture is not
/// released (nor replaced again) meanwhile.
fn look(w: &Watch, remake: bool) -> Census {
    let _looking = lock(&LOOKING);
    let live = lock(&LIVE).get(&w.texture) == Some(&w.frame);
    let old = w.old.as_ref().map_or(0, |o| o.as_raw() as usize);
    let mut c = Census::default();
    crate::descriptor::each_host_heap(|h| h.census(w.texture, old, w.new, remake && live, &mut c));
    c
}

/// The line of `w` (`released`: the texture was released, or replaced
/// again, since: its new host texture's address may be another's).
fn line(w: &Watch) {
    let released = lock(&LIVE).get(&w.texture) != Some(&w.frame);
    let ran = w.at_run.is_some();
    let at_run = w.at_run.as_ref().map_or(0, |c| c.title_on_old);
    let remade = w.at_run.as_ref().map_or(0, |c| c.title_remade);
    let c = look(w, false);
    tracing::info!(
        "copy keeps: slots texture={:#x} frame={} now={} ran={ran} released={released} title_on_old_at_run={at_run} title_remade={remade} title_on_old={} dynamic_on_old={} title_on_new={} dynamic_on_new={} first_title_on_old=[{}] (VICTORY_COPY_KEEPS={})",
        w.texture,
        w.frame,
        crate::frame::current(),
        c.title_on_old,
        c.dynamic_on_old,
        c.title_on_new,
        c.dynamic_on_new,
        c.first_on_old.join("; "),
        super::mode()
    );
}

#[cfg(test)]
#[path = "keeps_slots_tests.rs"]
mod tests;
