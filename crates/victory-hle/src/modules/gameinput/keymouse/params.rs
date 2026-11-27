//! The mouse's settings, from the environment, read once: a value that is
//! missing or not valid keeps the default (and says so in the log).

/// Settings, read once from the environment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Params {
    /// `FLAMINGO_MOUSE=0` turns the mouse off (no look, no capture).
    pub enabled: bool,
    /// `FLAMINGO_MOUSE_SENS`, 0.05 to 20: deflection per count.
    pub sens: f64,
    /// `FLAMINGO_MOUSE_DEADZONE`, 0 to 0.9: the title's dead zone.
    pub deadzone: f64,
    /// `FLAMINGO_MOUSE_INVERT_Y=1`: moving the mouse away looks down.
    pub invert_y: bool,
}

impl Default for Params {
    fn default() -> Params {
        Params { enabled: true, sens: 1.0, deadzone: 0.24, invert_y: false }
    }
}

impl Params {
    /// From the environment; a value that is not valid keeps the default.
    pub(crate) fn from_env() -> Params {
        Params::parse(|name| std::env::var(name).ok())
    }

    /// From `get`, which gives a variable's value.
    pub(crate) fn parse(get: impl Fn(&str) -> Option<String>) -> Params {
        let d = Params::default();
        let p = Params {
            enabled: flag(&get, "FLAMINGO_MOUSE", d.enabled),
            sens: number(&get, "FLAMINGO_MOUSE_SENS", d.sens, 0.05..=20.0),
            deadzone: number(&get, "FLAMINGO_MOUSE_DEADZONE", d.deadzone, 0.0..=0.9),
            invert_y: flag(&get, "FLAMINGO_MOUSE_INVERT_Y", d.invert_y),
        };
        tracing::info!(?p, "mouse settings");
        p
    }
}

fn flag(get: &impl Fn(&str) -> Option<String>, name: &str, default: bool) -> bool {
    match get(name).as_deref().map(str::trim) {
        None => default,
        Some("1") => true,
        Some("0") => false,
        Some(other) => {
            tracing::warn!(name, value = other, "not 0 or 1; the default is kept");
            default
        }
    }
}

fn number(
    get: &impl Fn(&str) -> Option<String>,
    name: &str,
    default: f64,
    range: std::ops::RangeInclusive<f64>,
) -> f64 {
    let Some(text) = get(name) else {
        return default;
    };
    match text.trim().parse::<f64>() {
        Ok(v) if v.is_finite() && range.contains(&v) => v,
        _ => {
            tracing::warn!(name, value = text, ?range, "not a number in range; the default is kept");
            default
        }
    }
}

#[cfg(test)]
mod tests;
