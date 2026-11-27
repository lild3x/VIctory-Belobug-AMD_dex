use super::*;

/// Both stages of the pass compile with the system's compiler.
#[test]
fn the_shaders_compile() {
    use windows::core::s;
    assert!(super::super::compile(SOURCE, s!("corner"), s!("vs_5_1")).is_ok());
    assert!(super::super::compile(SOURCE, s!("shade"), s!("ps_5_1")).is_ok());
}

/// The host makes the pass's pipeline for every swap chain format, with
/// either fusion (where there is a card).
#[test]
fn the_pipelines_are_made_for_every_swap_chain_format() {
    let Some(host) = crate::host::host() else { return };
    for format in [28, 87, 24, 10] {
        for alpha in [Alpha::Premultiplied, Alpha::Straight] {
            let made = make(host, DXGI_FORMAT(format), alpha);
            assert!(made.is_ok(), "{format} {alpha:?}: {:?}", made.err());
        }
    }
}
