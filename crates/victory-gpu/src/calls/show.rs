//! The calls as a report lists them.

use std::fmt::{self, Write};

use super::clock;
use super::ring::Call;

/// Names an import by its number in the loader's table.
pub type Names<'a> = &'a dyn Fn(u32) -> Option<&'static str>;

/// What a report's calls are written against.
pub(super) struct View<'a> {
    /// The report's moment.
    pub(super) now_us: u64,
    pub(super) names: Names<'a>,
}

/// How a value is written.
#[derive(Clone, Copy)]
pub(super) enum Radix {
    Dec,
    Hex,
}

/// What a kind of call is called and what its arguments are.
pub(super) struct Shape {
    pub(super) name: &'static str,
    pub(super) args: [(&'static str, Radix); 3],
    /// Whether the result is an HRESULT worth writing.
    pub(super) result: bool,
}

const NONE: (&str, Radix) = ("", Radix::Dec);

/// The shape of the kind `what` (`super::What` as a number).
pub(super) fn shape(what: u32) -> Shape {
    use Radix::{Dec, Hex};
    let (name, args, result) = match what {
        1 => ("present", [("frame", Dec), ("planes", Dec), NONE], false),
        2 => (
            "submit",
            [("lists", Dec), ("parts", Dec), ("late", Dec)],
            false,
        ),
        3 => ("submitted", [("lists", Dec), ("card_us", Dec), NONE], false),
        4 => (
            "committed",
            [("bytes", Dec), ("format", Dec), ("dimension", Dec)],
            true,
        ),
        5 => (
            "placed",
            [("bytes", Dec), ("format", Dec), ("offset", Hex)],
            true,
        ),
        6 => ("heap", [("bytes", Dec), ("flags", Hex), NONE], true),
        7 => (
            "at_address",
            [("bytes", Dec), ("format", Dec), ("address", Hex)],
            true,
        ),
        8 => ("pipeline", [("kind", Dec), ("object", Hex), NONE], true),
        9 => ("device_lost", [NONE, NONE, NONE], false),
        10 => ("title_exit", [("code", Hex), NONE, NONE], false),
        11 => ("call", [("rcx", Hex), ("rdx", Hex), ("r8", Hex)], false),
        _ => ("?", [NONE, NONE, NONE], false),
    };
    Shape { name, args, result }
}

/// One call, as long before the report as it was.
pub(super) fn call(out: &mut dyn Write, c: &Call, view: &View<'_>) -> fmt::Result {
    let shape = shape(c.what);
    let ago = view.now_us.saturating_sub(clock::us_of(c.at)) as f64 / 1000.0;
    write!(out, "  {ago:>10.1} ms ago  ")?;
    match (c.what, (view.names)(c.result)) {
        (11, Some(name)) => out.write_str(name)?,
        (11, None) => write!(out, "import #{}", c.result)?,
        _ => out.write_str(shape.name)?,
    }
    for ((label, radix), value) in shape.args.iter().zip(c.args) {
        match (label.is_empty(), radix) {
            (true, _) => {}
            (false, Radix::Dec) => write!(out, " {label}={value}")?,
            (false, Radix::Hex) => write!(out, " {label}={value:#x}")?,
        }
    }
    match (shape.result, c.result) {
        (false, _) => {}
        (true, 0) => out.write_str(" -> ok")?,
        (true, hr) => write!(out, " -> {hr:#010x}")?,
    }
    out.write_char('\n')
}
