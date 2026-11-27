//! Which draw a recording thread is preparing ([`super`]): whether it is a
//! bake draw, and how many of its tables found no dynamic slot.

use std::cell::Cell;

thread_local! {
    static IN_BAKE: Cell<bool> = const { Cell::new(false) };
    static REFUSED: Cell<u32> = const { Cell::new(0) };
}

/// A draw or dispatch is being bound (`bake`: a bake draw). Returns `bake`.
pub(crate) fn begin(bake: bool) -> bool {
    IN_BAKE.set(bake);
    REFUSED.set(0);
    #[cfg(feature = "diagnostics")]
    super::check::DRAW.set(0);
    bake
}

/// Whether the draw being bound is a bake draw (only while something of
/// [`super`] is on).
pub(crate) fn in_bake() -> bool {
    IN_BAKE.get()
}

/// A table of the draw being bound found no dynamic slot.
pub(crate) fn note_refused() {
    REFUSED.set(REFUSED.get().saturating_add(1));
    #[cfg(feature = "diagnostics")]
    crate::slotstat::refused();
}

/// The tables of the draw being bound that found no dynamic slot.
pub(crate) fn refused() -> u32 {
    REFUSED.get()
}
