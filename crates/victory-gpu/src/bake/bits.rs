//! `VICTORY_BAKE_CHECK` (diagnostics), levels added together: 1 sources and
//! read-backs, 2 late check, 4 check by stage (read-backs of what bakes
//! drew, destinations, what may write over them), 8 the light check by
//! stage: only destinations 512 texels wide and more, read back after their
//! copy and 2, 8 and 30 frames on, and the uploads that run over them;
//! nothing a bake drew is read back.

use std::sync::OnceLock;

pub(super) fn check_bits() -> u8 {
    static ON: OnceLock<u8> = OnceLock::new();
    *ON.get_or_init(|| {
        if cfg!(feature = "diagnostics") {
            super::switch("VICTORY_BAKE_CHECK")
        } else {
            0
        }
    })
}

/// `VICTORY_BAKE_CHECK` with 1.
pub(crate) fn check() -> bool {
    check_bits() & 1 != 0
}

/// `VICTORY_BAKE_CHECK` with 2.
pub(crate) fn late_check() -> bool {
    check_bits() & 2 != 0
}

/// With 4: the check by stage, all of it (`crate::bake_check::stages`).
#[cfg(feature = "diagnostics")]
pub(crate) fn stages_check() -> bool {
    stages(check_bits())
}

/// With 4 or 8: destinations are followed (with 8 alone, the wide ones).
#[cfg(feature = "diagnostics")]
pub(crate) fn dests_check() -> bool {
    dests(check_bits())
}

/// With 1 or 4: bake draws are read back.
#[cfg(feature = "diagnostics")]
pub(crate) fn draw_check() -> bool {
    read_back(check_bits())
}

/// With 1, 4 or 8: bake draws are numbered.
#[cfg(feature = "diagnostics")]
pub(crate) fn numbered() -> bool {
    counted(check_bits())
}

#[cfg(feature = "diagnostics")]
fn stages(bits: u8) -> bool {
    bits & 4 != 0
}

#[cfg(feature = "diagnostics")]
fn dests(bits: u8) -> bool {
    bits & 12 != 0
}

#[cfg(feature = "diagnostics")]
fn read_back(bits: u8) -> bool {
    bits & 5 != 0
}

#[cfg(feature = "diagnostics")]
fn counted(bits: u8) -> bool {
    bits & 13 != 0
}

#[cfg(test)]
mod tests {
    use super::{counted, dests, read_back, stages};

    /// 8 follows destinations and numbers bake draws without reading back
    /// what they drew; 4 does all of it.
    #[test]
    fn the_light_check_follows_destinations_and_reads_no_bake_back() {
        for (bits, want) in [
            (8, [false, true, false, true]),
            (4, [true, true, true, true]),
            (12, [true, true, true, true]),
            (1, [false, false, true, true]),
            (2, [false, false, false, false]),
            (0, [false, false, false, false]),
        ] {
            assert_eq!(
                [stages(bits), dests(bits), read_back(bits), counted(bits)],
                want,
                "{bits}"
            );
        }
    }
}
