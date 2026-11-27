//! `VICTORY_BAKE_SHOW_NOW=1` or `2` before a bake draw ([`super::show_now`]),
//! and its line: what became of the slots waiting to be shown, and why
//! those left waiting were.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::descriptor::host::HostHeap;
use crate::host::HostList;

/// `VICTORY_BAKE_SHOW_NOW=2`: a slot whose upload is in another list, not
/// submitted yet, is shown too.
fn trusts_lists() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| super::switch("VICTORY_BAKE_SHOW_NOW") == 2)
}

/// Since the start: uses; slots made; made trusting another list; left
/// waiting because the list of their upload was not submitted (noted this
/// frame, in an earlier one), because their upload ahead was on its way,
/// because none was; gone; the microseconds of the uses; those waited for
/// the uploads ahead.
static SHOWN: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

/// Before a bake draw recorded into `list`: [`HostHeap::bake_show_now`].
pub(super) fn show(list: &HostList, host: &HostHeap) {
    let began = std::time::Instant::now();
    let (counts, waited) = host.bake_show_now(list, trusts_lists());
    SHOWN[9].fetch_add(waited, Relaxed);
    if counts == [0; 7] {
        return;
    }
    let us = began.elapsed().as_micros() as u64;
    let uses = SHOWN[0].fetch_add(1, Relaxed) + 1;
    for (all, n) in SHOWN[1..9].iter().zip(counts.into_iter().chain([us])) {
        all.fetch_add(n, Relaxed);
    }
    super::remedy(uses, || line(uses));
}

fn line(uses: u64) {
    let [
        _,
        made,
        trusted,
        list,
        old,
        ahead,
        nowhere,
        gone,
        us,
        waited,
    ] = SHOWN.each_ref().map(|c| c.load(Relaxed));
    tracing::info!(
        "bake remedy: show_now uses={uses} made={made} left_waiting={} gone={gone} ms={:.1} trusted={trusted} left_list_unsubmitted={} (noted_in_earlier_frame={old}) left_ahead_on_way={ahead} left_ahead_none_on_way={nowhere} wait_landed_ms={:.1} (since the start; VICTORY_BAKE_SHOW_NOW={})",
        list + old + ahead + nowhere,
        us as f64 / 1e3,
        list + old,
        waited as f64 / 1e3,
        if trusts_lists() { 2 } else { 1 },
    );
}
