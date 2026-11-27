//! The mouse as a right stick. A pad stick is a speed: the title turns the
//! camera by the deflection times the time until its next look. So each time
//! the title takes a reading, the mouse's travel since the last one becomes a
//! deflection of travel over elapsed time; what is beyond full deflection is
//! kept for the next readings, and a deflection that is not zero is lifted
//! past the title's dead zone. The camera then turns by how far the mouse
//! moved, however rarely the title looks (6 to 12 frames a second here).

/// Mouse counts a second that make full deflection at sensitivity 1
/// (about 7 cm a second with a 1000 counts-per-inch mouse).
pub(crate) const FULL_RATE: f64 = 3000.0;
/// Readings closer than this (µs) share one deflection: a title that reads
/// twice a frame neither halves nor drops the second's travel.
pub(crate) const MIN_GAP: u64 = 4_000;
/// A longer gap (µs) counts as this long: after a pause (loading, a menu
/// that does not read the pad) the first look is not a crawl.
pub(crate) const MAX_GAP: u64 = 250_000;
/// Travel kept for later is at most this many seconds of full deflection,
/// so a pause never turns into seconds of spinning.
pub(crate) const MAX_KEPT: f64 = 1.0;

pub(crate) use super::params::Params;

/// The travel not yet turned into deflection, and the deflection the title
/// sees until its next reading.
#[derive(Debug, Default)]
pub(crate) struct Look {
    /// Counts, x right and y down, as the mouse reports them.
    kept: [f64; 2],
    /// When travel was last turned into deflection (µs).
    last: Option<u64>,
    held: [f32; 2],
}

impl Look {
    pub(crate) const fn new() -> Look {
        Look { kept: [0.0; 2], last: None, held: [0.0; 2] }
    }

    /// The deflection the stand-in pad shows now (x, y up positive).
    pub(crate) fn held(&self) -> [f32; 2] {
        self.held
    }

    /// Forgets travel and deflection (the mouse was let go).
    pub(crate) fn reset(&mut self) {
        *self = Look::new();
    }

    /// A reading at `now` (µs), `moved` counts since the last call: the
    /// deflection it shows.
    pub(crate) fn take(&mut self, moved: [i64; 2], now: u64, p: &Params) -> [f32; 2] {
        let cap = MAX_KEPT * FULL_RATE / p.sens;
        self.kept = shorten([self.kept[0] + moved[0] as f64, self.kept[1] + moved[1] as f64], cap);
        let Some(last) = self.last else {
            self.last = Some(now);
            return self.held;
        };
        let gap = now.saturating_sub(last);
        if gap < MIN_GAP {
            return self.held;
        }
        let full = gap.min(MAX_GAP) as f64 / 1e6 * FULL_RATE / p.sens;
        let used = shorten(self.kept, full);
        self.kept = [self.kept[0] - used[0], self.kept[1] - used[1]];
        let up = if p.invert_y { used[1] } else { -used[1] };
        let [x, y] = past_dead_zone([used[0] / full, up / full], p.deadzone);
        self.last = Some(now);
        self.held = [x as f32, y as f32];
        self.held
    }
}

/// `v`, shortened to length `max` if it is longer.
fn shorten(v: [f64; 2], max: f64) -> [f64; 2] {
    let length = v[0].hypot(v[1]);
    if length <= max {
        return v;
    }
    [v[0] * max / length, v[1] * max / length]
}

/// A deflection of length 0 to 1 mapped onto `deadzone` to 1 along its own
/// direction (the title's dead zone is round), zero staying zero.
pub(crate) fn past_dead_zone(v: [f64; 2], deadzone: f64) -> [f64; 2] {
    let length = v[0].hypot(v[1]);
    if length < 1e-9 {
        return [0.0; 2];
    }
    let scale = (deadzone + (1.0 - deadzone) * length.min(1.0)) / length;
    [v[0] * scale, v[1] * scale]
}

#[cfg(test)]
mod tests;
