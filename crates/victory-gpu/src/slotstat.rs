//! Numbers about the dynamic descriptor slots tables are made in
//! (`VICTORY_DYNAMIC_STATS=1`, diagnostics only; off): one line, starting
//! `dynamic slots:`, with each frame-rate line, per frame. What tables ask
//! (how many slots each), how much of that the shaders name, how much is the
//! same table made again by another list in the frame, the most slots held
//! at once, and the tables refused by the kind of work that asked.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;

/// The kinds of work that ask for tables, by [`kind`]'s number; the bake is
/// counted on its own as well.
const KINDS: [&str; 7] = [
    "direct",
    "dispatch",
    "mesh",
    "indirect_draw",
    "indirect_indexed",
    "indirect_dispatch",
    "indirect_mesh",
];

thread_local! {
    static KIND: Cell<u8> = const { Cell::new(0) };
}

/// `VICTORY_DYNAMIC_STATS=1`.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_DYNAMIC_STATS").is_some_and(|v| v == "1"))
}

/// The work being prepared on this thread is of kind `k` ([`KINDS`]).
pub(crate) fn kind(k: u8) {
    KIND.set(k);
}

/// The kind of an indirect execution's records (PC numbering: 0 draw, 1
/// indexed draw, 2 dispatch, 10 mesh dispatch), as [`kind`] numbers them.
pub(crate) fn indirect(kind: u32) -> u8 {
    match kind {
        0 => 3,
        1 => 4,
        2 => 5,
        _ => 6,
    }
}

#[derive(Default)]
struct Interval {
    /// Slots each table asked for.
    sizes: Vec<u32>,
    /// Slots the shaders name of them.
    named: u64,
    /// This frame's tables by key, with the list that made each.
    keys: HashMap<(u64, u32, u64), usize>,
    frame: u64,
    /// Tables already made by another list this frame, and their slots.
    again: [u64; 2],
    /// The most slots held at once, of how many.
    peak: (u32, u32),
    /// Refused, by kind, then of them for bake draws.
    refused: [u64; 8],
}

static STATS: Mutex<Option<Interval>> = Mutex::new(None);

fn with(f: impl FnOnce(&mut Interval)) {
    if on() {
        f(STATS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Interval::default));
    }
}

/// A table of `n` slots (`named` of which the shader names) is asked for by
/// `list` (its address); `key` as `crate::draw` `fresh_tables` has it, none
/// for a one-view table.
pub(crate) fn asked(
    key: Option<(u64, u32, u64)>,
    n: u32,
    named: impl FnOnce() -> u32,
    list: usize,
) {
    with(|s| {
        s.sizes.push(n);
        s.named += u64::from(named());
        let frame = crate::frame::current();
        if s.frame != frame {
            s.frame = frame;
            s.keys.clear();
        }
        if let Some(key) = key
            && s.keys.insert(key, list).is_some_and(|other| other != list)
        {
            s.again[0] += 1;
            s.again[1] += u64::from(n);
        }
    });
}

/// The table asked last on this thread found no slots.
pub(crate) fn refused() {
    with(|s| {
        s.refused[usize::from(KIND.get()).min(6)] += 1;
        s.refused[7] += u64::from(crate::bake::in_bake());
    });
}

/// `held` of `of` slots are taken now.
pub(crate) fn held(held: u32, of: u32) {
    with(|s| {
        if held > s.peak.0 {
            s.peak = (held, of);
        }
    });
}

/// The line, per frame over `frames`.
pub(crate) fn log(frames: f64) {
    let Some(s) = (if on() {
        STATS.lock().unwrap_or_else(|e| e.into_inner()).take()
    } else {
        None
    }) else {
        return;
    };
    let mut sizes = s.sizes;
    sizes.sort_unstable();
    let per = |v: u64| v as f64 / frames.max(1.0);
    let asked: u64 = sizes.iter().map(|&n| u64::from(n)).sum();
    let over = sizes.iter().filter(|&&n| n > 64).count() as u64;
    let refused: u64 = s.refused[..7].iter().sum();
    let kinds: Vec<String> = KINDS
        .iter()
        .zip(s.refused)
        .map(|(k, n)| format!("{k}={:.0}", per(n)))
        .collect();
    tracing::info!(
        "dynamic slots: per frame {:.0} tables {:.0} slots; n min {} median {} max {}, {:.0} tables over 64; {:.0} slots named by the shaders ({:.0} reserved between them); {:.0} tables another list made the same this frame ({:.0} slots); peak held {} of {}; refused {:.0} ({}; bake={:.0}) (VICTORY_DYNAMIC_STATS=1)",
        per(sizes.len() as u64),
        per(asked),
        sizes.first().copied().unwrap_or(0),
        sizes.get(sizes.len() / 2).copied().unwrap_or(0),
        sizes.last().copied().unwrap_or(0),
        per(over),
        per(s.named),
        per(asked.saturating_sub(s.named)),
        per(s.again[0]),
        per(s.again[1]),
        s.peak.0,
        s.peak.1,
        per(refused),
        kinds.join(" "),
        per(s.refused[7]),
    );
}
