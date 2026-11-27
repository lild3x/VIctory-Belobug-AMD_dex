//! The line of a destination of the bake ([`super`]): the bakes recorded
//! into its list before its copy and how their targets measured, then its
//! level 0 right after the copy and 2, 8 and 30 frames later, and whether
//! the later ones are what it was after the copy.

use std::sync::Mutex;

use super::{AFTER, Dest, lock};
use crate::bake_check::bc::Blocks;

/// How each bake's targets measured: targets, rough at most, black at least.
static TARGETS: Mutex<std::collections::BTreeMap<u64, [u32; 3]>> =
    Mutex::new(std::collections::BTreeMap::new());

/// A bake's target measured `rough` and `black` per mille.
pub(crate) fn target_landed(bake: u64, rough: u32, black: u32) {
    let mut targets = lock(&TARGETS);
    let t = targets.entry(bake).or_insert([0, 0, 1000]);
    *t = [t[0] + 1, t[1].max(rough), t[2].min(black)];
    while targets.len() > 4096 {
        targets.pop_first();
    }
}

/// The lines of the destinations whose looks have all landed, or that
/// waited 90 frames, which are no longer followed.
pub(super) fn done(dests: &mut Vec<Dest>, frame: u64) {
    let over = |d: &Dest| d.looks.iter().all(Option::is_some) || d.frame + 90 < frame;
    let (said, kept): (Vec<Dest>, Vec<Dest>) = std::mem::take(dests).into_iter().partition(over);
    *dests = kept;
    for d in said {
        tracing::info!("{}", line(&d));
    }
}

/// A look at a level: fingerprint, blocks all zeros and of noise.
fn look_text(b: Option<&Blocks>) -> String {
    let Some(b) = b else {
        return "[none]".into();
    };
    let colour = b.colour.map_or("-".into(), |[e, n, both]| {
        format!("far_ends={e} far_neighbours={n} both={both}")
    });
    format!("[print={:016x} zero={} {colour}]", b.print, b.zero)
}

/// The bands of rows of blocks that differ between `a` and `b`.
fn bands(a: &Blocks, b: &Blocks) -> String {
    let differ = (0..a.bands.len()).filter(|&i| a.bands[i] != b.bands[i]);
    differ.map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

/// How the targets of `bakes` measured.
fn targets_text(bakes: &[u64]) -> String {
    let targets = lock(&TARGETS);
    let text = |b: &u64| match targets.get(b) {
        Some([n, rough, black]) => format!("{b}:targets={n},rough_max={rough},black_min={black}"),
        None => format!("{b}:none"),
    };
    bakes.iter().map(text).collect::<Vec<_>>().join(" ")
}

/// The line of destination `d`.
pub(super) fn line(d: &Dest) -> String {
    let first = d.looks[0];
    let versus = |s: usize| match (first, d.looks[s]) {
        (Some(a), Some(b)) if a.print == b.print => format!("{}:same", AFTER[s - 1]),
        (Some(a), Some(b)) => format!("{}:changed(bands={})", AFTER[s - 1], bands(&a, &b)),
        _ => format!("{}:-", AFTER[s - 1]),
    };
    let versus: Vec<String> = (1..4).map(versus).collect();
    let looks = d.looks.each_ref().map(|l| look_text(l.as_ref()));
    format!(
        "bake check: stages dest={:#x} format={} frame={} list={:#x} bakes=[{}] after_copy={} after_2={} after_8={} after_30={} vs_after_copy=[{}]",
        d.resource,
        d.format,
        d.frame,
        d.list,
        targets_text(&d.bakes),
        looks[0],
        looks[1],
        looks[2],
        looks[3],
        versus.join(" ")
    )
}
