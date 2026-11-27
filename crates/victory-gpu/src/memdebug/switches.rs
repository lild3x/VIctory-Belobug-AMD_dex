//! The `env` and `switches` lines (`crate::memdebug`): at the start, the
//! switches the variables alone decide; once before the first `tick`, the
//! switches as the layer took them. So a run's log shows which acted: each
//! is what the code decided, not the text of the variable; and `untrimmed`
//! names every `VICTORY_*` whose value has spaces around it, which a switch
//! compared as `1` or `0` does not take (cmd's `set VICTORY_X=0 & start.cmd`
//! leaves one).

use super::line;

/// The names, joined by commas, of the variables in `vars` that start with
/// `VICTORY_` and whose value is not its own trim (`none`: there are none).
fn untrimmed(vars: impl Iterator<Item = (String, String)>) -> String {
    let mut names: Vec<String> = vars
        .filter(|(name, value)| name.starts_with("VICTORY_") && value.trim() != value)
        .map(|(name, _)| name)
        .collect();
    names.sort();
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(",")
    }
}

/// The process's variables, as text.
fn variables() -> impl Iterator<Item = (String, String)> {
    std::env::vars_os().map(|(n, v)| {
        (
            n.to_string_lossy().into_owned(),
            v.to_string_lossy().into_owned(),
        )
    })
}

/// The `env` line: the switches the variables alone decide, at the start
/// (the shader cache's phase), before there is a device or a frame.
pub(super) fn early() {
    let on = |b: bool| u8::from(b);
    line(
        "env",
        format_args!(
            "thin_asked={} rt_resolve_left_out={} keep_freed={} levels_asked={} card_buffers={} buffers_room_kept={} \
             untrimmed={}",
            on(crate::list::thin::wanted()),
            on(crate::pipeline::rt_resolve_left_out()),
            on(crate::host::keep_freed()),
            on(std::env::var_os("VICTORY_LEVELS_ON_DEMAND").is_some_and(|v| v == "1")),
            on(crate::shadow::cards()),
            on(crate::shadow::card_room_kept_on()),
            untrimmed(variables())
        ),
    );
}

/// The line, with the card's budget at that moment.
pub(super) fn switches(budget: u64) {
    let (least, most) = crate::shadow::card_limits();
    let asked = std::env::var_os("VICTORY_LEVELS_ON_DEMAND").is_some_and(|v| v == "1");
    let on = |b: bool| u8::from(b);
    line(
        "switches",
        format_args!(
            "thin_asked={} thin_on={} rt_resolve_left_out={} keep_freed={} levels_asked={} levels_on={} tier={} \
             levels_floor_kb={} held_only={} pool={} card_buffers={} buffers_least_kb={} buffers_most_mb={} \
             buffers_room_kept={} windows_most_mb={} targets_room_kept_mb={} texture_room_percent={} budget_mb={} \
             untrimmed={}",
            on(crate::list::thin::wanted()),
            on(crate::list::thin::on()),
            on(crate::pipeline::rt_resolve_left_out()),
            on(crate::host::keep_freed()),
            on(asked),
            on(crate::tiles::wanted()),
            crate::tiles::tier(),
            crate::tiles::floor() >> 10,
            on(crate::resource::held_only()),
            on(crate::pool::on()),
            on(crate::shadow::cards()),
            least >> 10,
            most >> 20,
            on(crate::shadow::card_room_kept_on()),
            crate::shadow::window_card_most() >> 20,
            crate::resource::targets_room_kept() >> 20,
            crate::resource::room_percent(),
            budget >> 20,
            untrimmed(variables())
        ),
    );
}

/// The last `env` and `switches` lines written, for the crash reports.
static KEPT: std::sync::Mutex<[String; 2]> = std::sync::Mutex::new([String::new(), String::new()]);

/// Keeps a copy of `text` if it is an `env` or a `switches` line.
pub(super) fn keep(kind: &str, text: &str) {
    let at = match kind {
        "env" => 0,
        "switches" => 1,
        _ => return,
    };
    if let Ok(mut kept) = KEPT.lock() {
        kept[at] = text.trim_end().to_owned();
    }
}

/// The `env` and `switches` lines written so far (empty where none was);
/// `None` while another thread holds them.
pub(crate) fn kept() -> Option<[String; 2]> {
    KEPT.try_lock().ok().map(|kept| kept.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_with_spaces_around_them_are_named() {
        let vars = [
            ("VICTORY_RT_RESOLVE", "0 "),
            ("VICTORY_THIN", "1"),
            ("PATH", " x "),
            ("VICTORY_AMBIENT_AIR", " 1.5"),
        ];
        let named = untrimmed(vars.iter().map(|&(n, v)| (n.to_owned(), v.to_owned())));
        assert_eq!(named, "VICTORY_AMBIENT_AIR,VICTORY_RT_RESOLVE");
        assert_eq!(
            untrimmed(std::iter::once(("VICTORY_THIN".to_owned(), "1".to_owned()))),
            "none"
        );
    }
}
