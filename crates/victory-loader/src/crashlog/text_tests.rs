use super::*;

/// What a sink with `room` bytes of buffer hands to its flush, as text.
fn through(
    room: usize,
    write: impl FnOnce(&mut Sink<'_, &mut dyn FnMut(&[u8])>) -> std::fmt::Result,
) -> String {
    let mut out = Vec::new();
    let mut buf = vec![0u8; room];
    {
        let mut flush = |b: &[u8]| out.extend_from_slice(b);
        let mut sink = Sink::new(&mut buf, &mut flush as &mut dyn FnMut(&[u8]));
        write(&mut sink).unwrap();
        sink.flush();
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn the_first_line_names_the_kind_and_the_fields() {
    let text = through(256, |s| {
        header(
            s,
            Kind::Exception,
            4242,
            17,
            1500,
            &[("code", &"0xc0000005"), ("at", &"title.exe+0x1234")],
        )
    });
    assert_eq!(
        text,
        "victory-crash kind=exception pid=4242 thread=17 t_ms=1500 code=0xc0000005 at=title.exe+0x1234\n"
    );
}

#[test]
fn every_kind_has_the_contracts_name() {
    let names: Vec<_> = [
        Kind::Panic,
        Kind::Exception,
        Kind::DeviceRemoved,
        Kind::Hang,
        Kind::Watchdog,
    ]
    .iter()
    .map(|k| k.name())
    .collect();
    assert_eq!(
        names,
        ["panic", "exception", "device-removed", "hang", "watchdog"]
    );
}

#[test]
fn a_field_value_with_spaces_stays_one_field() {
    let text = through(256, |s| {
        header(s, Kind::Panic, 1, 2, 3, &[("thread_name", &"a b=c")])
    });
    assert!(text.ends_with(" thread_name=a_b_c\n"), "{text}");
}

#[test]
fn sections_have_the_contracts_heading() {
    let text = through(64, |s| section(s, "calls"));
    assert_eq!(text, "\n== calls ==\n");
}

#[test]
fn a_small_buffer_flushes_as_it_fills_and_loses_nothing() {
    let long = "x".repeat(1000);
    let text = through(7, |s| {
        std::fmt::Write::write_str(s, &long)?;
        std::fmt::Write::write_str(s, "end")
    });
    assert_eq!(text, format!("{long}end"));
}

#[test]
fn file_names_follow_the_contract() {
    assert_eq!(report_name(Kind::Exception, 77, 0), "crash-77.txt");
    assert_eq!(report_name(Kind::DeviceRemoved, 77, 0), "crash-77.txt");
    assert_eq!(report_name(Kind::Hang, 77, 3), "hang-77-3.txt");
    assert_eq!(dump_name(77), "crash-77.dmp");
}

#[test]
fn only_zero_switches_it_off() {
    assert!(switched_on(None));
    assert!(switched_on(Some("1")));
    assert!(switched_on(Some("")));
    assert!(!switched_on(Some("0")));
    assert!(!switched_on(Some(" 0 ")));
}

#[test]
fn known_exception_codes_are_named() {
    assert_eq!(exception_name(0xC000_0005), "access violation");
    assert_eq!(exception_name(0xC000_00FD), "stack overflow");
    assert_eq!(exception_name(0xE06D_7363), "C++ exception");
    assert_eq!(exception_name(0x8000_0003), "breakpoint (an assertion)");
    assert_eq!(exception_name(0x1234_5678), "exception");
}

#[test]
fn title_calls_are_kept_only_with_one() {
    assert!(!title_calls_on(None));
    assert!(!title_calls_on(Some("")));
    assert!(!title_calls_on(Some("0")));
    assert!(!title_calls_on(Some("yes")));
    assert!(title_calls_on(Some("1")));
    assert!(title_calls_on(Some(" 1 ")));
}

#[test]
fn hang_seconds_default_and_off() {
    assert_eq!(hang_seconds(None), Some(20));
    assert_eq!(hang_seconds(Some("45")), Some(45));
    assert_eq!(hang_seconds(Some("0")), None);
    assert_eq!(hang_seconds(Some("x")), Some(20));
}

#[test]
fn a_section_hands_over_what_came_before_it() {
    let mut handed = Vec::new();
    let mut buf = [0u8; 64];
    {
        let mut flush = |b: &[u8]| handed.push(String::from_utf8(b.to_vec()).unwrap());
        let mut sink = Sink::new(&mut buf, &mut flush as &mut dyn FnMut(&[u8]));
        std::fmt::Write::write_str(&mut sink, "head\n").unwrap();
        Sections::section(&mut sink, "what").unwrap();
        sink.flush();
    }
    assert_eq!(handed, ["head\n", "\n== what ==\n"]);
}
