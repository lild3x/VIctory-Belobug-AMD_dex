use super::*;

const MS: u64 = 1000;

/// A look whose last reading was at time 0.
fn started(p: &Params) -> Look {
    let mut look = Look::new();
    assert_eq!(look.take([0, 0], 0, p), [0.0, 0.0]);
    look
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
}

/// The deflection before the dead zone lift, along x.
fn linear(out: f32, deadzone: f64) -> f64 {
    if out == 0.0 {
        return 0.0;
    }
    (f64::from(out.abs()) - deadzone) / (1.0 - deadzone) * f64::from(out.signum())
}

#[test]
fn the_first_reading_only_starts_the_clock_and_keeps_the_travel() {
    let p = Params::default();
    let mut look = Look::new();
    assert_eq!(look.take([30, 0], 5 * MS, &p), [0.0, 0.0]);
    // 30 counts over 100 ms is a tenth of full deflection.
    let out = look.take([0, 0], 105 * MS, &p);
    assert!(close(out, [(0.24 + 0.76 * 0.1) as f32, 0.0]), "{out:?}");
}

#[test]
fn slow_travel_is_lifted_past_the_dead_zone() {
    let p = Params::default();
    let mut look = started(&p);
    let out = look.take([30, 0], 100 * MS, &p);
    assert!(close(out, [0.316, 0.0]), "{out:?}");
    let mut look = started(&p);
    let out = look.take([1, 0], 100 * MS, &p);
    assert!(
        out[0] > 0.24 && out[0] < 0.25,
        "one count still turns: {out:?}"
    );
}

#[test]
fn no_travel_rests_the_stick() {
    let p = Params::default();
    let mut look = started(&p);
    assert!(look.take([-60, 0], 100 * MS, &p)[0] < -0.24);
    assert_eq!(look.take([0, 0], 200 * MS, &p), [0.0, 0.0]);
    assert_eq!(look.held(), [0.0, 0.0]);
}

#[test]
fn fast_travel_saturates_and_the_rest_comes_in_later_readings() {
    let p = Params::default();
    let mut look = started(&p);
    // 750 counts in 100 ms: 2.5 times full deflection.
    assert_eq!(look.take([750, 0], 100 * MS, &p), [1.0, 0.0]);
    assert_eq!(look.take([0, 0], 200 * MS, &p), [1.0, 0.0]);
    let out = look.take([0, 0], 300 * MS, &p);
    assert!(close(out, [(0.24 + 0.76 * 0.5) as f32, 0.0]), "{out:?}");
    assert_eq!(look.take([0, 0], 400 * MS, &p), [0.0, 0.0]);
}

#[test]
fn saturation_keeps_the_direction() {
    let p = Params::default();
    let mut look = started(&p);
    let out = look.take([900, -1200], 100 * MS, &p);
    assert!(close(out, [0.6, 0.8]), "{out:?}");
}

#[test]
fn readings_close_together_share_one_deflection() {
    let p = Params::default();
    let mut look = started(&p);
    let first = look.take([60, 0], 100 * MS, &p);
    // A second reading 1 ms later: same deflection, its travel kept.
    assert_eq!(look.take([3, 0], 101 * MS, &p), first);
    // The next frame's reading counts from the first (103 ms, 3 counts).
    let out = look.take([0, 0], 203 * MS, &p);
    let expected = 3.0 / (0.103 * FULL_RATE);
    assert!(
        (linear(out[0], p.deadzone) - expected).abs() < 1e-5,
        "{out:?}"
    );
}

#[test]
fn travel_is_neither_lost_nor_counted_twice() {
    let p = Params {
        sens: 1.7,
        ..Default::default()
    };
    let mut look = started(&p);
    let (mut now, mut moved, mut turned) = (0, 0_i64, 0.0);
    let mut seed = 7_u64;
    for _ in 0..400 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let gap = 1 + (seed >> 33) % 170;
        let step = ((seed >> 20) % 201) as i64 - 100;
        let before = look.last;
        now += gap * MS;
        moved += step;
        let out = look.take([step, 0], now, &p);
        if look.last != before {
            let elapsed = (now - before.unwrap_or(0)).min(MAX_GAP) as f64 / 1e6;
            turned += linear(out[0], p.deadzone) * elapsed * FULL_RATE / p.sens;
        }
    }
    // The deflection the title sees is an f32: a thousandth of a count.
    let left = moved as f64 - turned;
    assert!(
        (left - look.kept[0]).abs() < 1e-3,
        "turned {turned}, kept {:?}",
        look.kept
    );
    assert!(look.kept[0].abs() < MAX_KEPT * FULL_RATE / p.sens);
}

#[test]
fn travel_kept_for_later_is_capped() {
    let p = Params::default();
    let mut look = started(&p);
    look.take([100_000, 0], 100 * MS, &p);
    assert!(look.kept[0] <= MAX_KEPT * FULL_RATE + 1e-9);
}

#[test]
fn y_is_up_positive_unless_inverted() {
    let p = Params::default();
    let mut look = started(&p);
    assert!(
        look.take([0, 30], 100 * MS, &p)[1] < -0.24,
        "the mouse pulled back looks down"
    );
    let p = Params {
        invert_y: true,
        ..Default::default()
    };
    let mut look = started(&p);
    assert!(look.take([0, 30], 100 * MS, &p)[1] > 0.24);
}

#[test]
fn sensitivity_scales_the_deflection() {
    let p = Params {
        sens: 2.0,
        deadzone: 0.0,
        ..Default::default()
    };
    let mut look = started(&p);
    assert!(close(look.take([30, 0], 100 * MS, &p), [0.2, 0.0]));
}

#[test]
fn the_dead_zone_lift_keeps_the_direction() {
    assert_eq!(past_dead_zone([0.0, 0.0], 0.24), [0.0, 0.0]);
    let [x, y] = past_dead_zone([0.03, 0.04], 0.24);
    assert!((x.hypot(y) - (0.24 + 0.76 * 0.05)).abs() < 1e-9);
    assert!((x / y - 0.75).abs() < 1e-9);
    let [x, y] = past_dead_zone([0.6, 0.8], 0.24);
    assert!((x.hypot(y) - 1.0).abs() < 1e-9);
}
