//! The host device's loss as the reports see it, and the card's memory as
//! last seen: a crash's report reads that copy rather than asking the
//! system, whose call may be the one that crashed.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

/// The host device, if it was made (this never makes it).
fn made() -> Option<&'static super::Host> {
    super::HOST.get()?.as_ref()
}

/// Why the host device was removed, if it was made and is gone.
pub fn device_lost() -> Option<String> {
    let host = made()?;
    // SAFETY: a plain query.
    let reason = unsafe { host.device.GetDeviceRemovedReason() };
    reason
        .err()
        .map(|e| format!("{:#010x} ({})", e.code().0 as u32, e.message()))
}

/// What the layer knows of the moment the device went: the submission on
/// the card, the trail of what was done to the host's objects, and, with
/// device-removed data on, the command and the address that faulted.
pub fn lost_context() -> String {
    let mut text = super::removal_context();
    match made() {
        Some(host) if super::dred_any() => text.push_str(&host.removal_data(&[])),
        _ => text.push_str(
            "; no device-removed data: a diagnostics build (start.cmd /diag) with VICTORY_D3D12_DRED=1 has it",
        ),
    }
    text
}

/// The card's memory as last seen ([`refresh_card`]): when (ms), the
/// budget and use of its own memory and of the PC's shared with it
/// (bytes), and the frames presented then.
static CARD: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Looks at the card's memory again (the guard's thread, once a second).
pub fn refresh_card() {
    let Some([own, shared]) = made().and_then(|h| h.video_memory_groups()) else {
        return;
    };
    let now_ms = crate::calls::now_us() / 1000;
    let values = [
        now_ms,
        own[0],
        own[1],
        shared[0],
        shared[1],
        crate::queue::presented(),
    ];
    for (to, value) in CARD.iter().zip(values) {
        to.store(value, Ordering::Relaxed);
    }
}

/// Writes the frames presented and the card's memory as last seen.
pub fn write_card(out: &mut dyn fmt::Write) -> fmt::Result {
    let [at, own_budget, own_used, shared_budget, shared_used, frames] =
        [0, 1, 2, 3, 4, 5].map(|i| CARD[i].load(Ordering::Relaxed));
    writeln!(out, "frames presented: {}", crate::queue::presented())?;
    for line in crate::memdebug::kept()
        .unwrap_or_default()
        .iter()
        .filter(|l| !l.is_empty())
    {
        writeln!(out, "{line}")?;
    }
    if own_budget == 0 {
        return writeln!(out, "the card's memory: not seen yet");
    }
    let ago = (crate::calls::now_us() / 1000).saturating_sub(at);
    writeln!(
        out,
        "the card's memory {ago} ms before this report (frame {frames}): its own: budget {} MB, in use {} MB; \
         the PC's shared with it: budget {} MB, in use {} MB",
        own_budget >> 20,
        own_used >> 20,
        shared_budget >> 20,
        shared_used >> 20
    )
}
