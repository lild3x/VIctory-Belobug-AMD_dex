use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static SEEN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A recorder that wipes the float argument registers, as a real one may
/// use them, to prove the stub keeps the caller's.
extern "system" fn record(index: u32, a: u64, b: u64, c: u64) {
    // SAFETY: only clobbers registers the asm declares.
    unsafe {
        std::arch::asm!(
            "xorps xmm0, xmm0", "xorps xmm1, xmm1", "xorps xmm2, xmm2", "xorps xmm3, xmm3",
            out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
        )
    };
    SEEN[0].store(u64::from(index), Ordering::SeqCst);
    SEEN[1].store(a, Ordering::SeqCst);
    SEEN[2].store(b, Ordering::SeqCst);
    SEEN[3].store(c, Ordering::SeqCst);
}

/// Six arguments: two integers and two floats in registers, two on the stack.
extern "system" fn target(a: u64, b: u64, c: f64, d: f64, e: u64, f: f64) -> f64 {
    a as f64 + b as f64 * 10.0 + c * 100.0 + d * 1000.0 + e as f64 * 10_000.0 + f * 100_000.0
}

type Target = extern "system" fn(u64, u64, f64, f64, u64, f64) -> f64;

#[test]
fn a_stub_notes_the_call_and_the_function_sees_every_argument() {
    set_recorder(record);
    let mut slots = vec![(0u32, target as *const () as usize)];
    bind(true, &mut slots, vec![(0, "probe.dll!Target".into())]).unwrap();
    assert_ne!(slots[0].1, target as *const () as usize, "bound to a stub");
    // SAFETY: the stub has the target's signature: it jumps to it.
    let stubbed: Target = unsafe { std::mem::transmute(slots[0].1) };
    let got = stubbed(1, 2, 3.0, 4.0, 5, 6.0);
    assert_eq!(got, target(1, 2, 3.0, 4.0, 5, 6.0));
    let index = SEEN[0].load(Ordering::SeqCst) as u32;
    assert_eq!(import_name(index), Some("probe.dll!Target"));
    assert_eq!(SEEN[1].load(Ordering::SeqCst), 1);
    assert_eq!(SEEN[2].load(Ordering::SeqCst), 2);
}

#[test]
fn data_imports_keep_their_address() {
    static ID: [u8; 16] = [7; 16];
    let data = (&raw const ID) as usize;
    let mut slots = vec![(0u32, data)];
    bind(true, &mut slots, vec![(0, "probe.dll!IID_Probe".into())]).unwrap();
    assert_eq!(slots[0].1, data);
}

#[test]
fn a_stub_is_its_size_and_ends_in_a_jump() {
    let code = stub(5, 0x1122_3344_5566_7788);
    assert_eq!(code.len(), STUB);
    let jump = code.iter().rposition(|&b| b != 0xCC).unwrap();
    assert_eq!(&code[jump - 1..=jump], [0xFF, 0xE0]);
    assert_eq!(
        &code[jump - 9..jump - 1],
        0x1122_3344_5566_7788u64.to_le_bytes()
    );
}

/// Where the function holding `at` begins (its unwind data's entry).
fn entry_start(at: u64) -> u64 {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let mut image = 0;
    // SAFETY: looks up the function table entry covering `at`.
    let entry = unsafe { RtlLookupFunctionEntry(at, &mut image, std::ptr::null_mut()) };
    assert!(!entry.is_null(), "no unwind data at {at:#x}");
    // SAFETY: a non-null entry of `image`.
    image + u64::from(unsafe { (*entry).BeginAddress })
}

/// Unwinds from inside itself, as a crash report does: where the function
/// above it begins.
extern "system" fn whose_caller(_: u64, _: u64, _: u64, _: u64) -> u64 {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureContext;
    use windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits;
    // SAFETY: a zeroed CONTEXT is valid; captured into our aligned copy.
    let mut context = crate::crash::Aligned16(unsafe { std::mem::zeroed() });
    // SAFETY: fills our context.
    unsafe { RtlCaptureContext(&mut context.0) };
    let (mut low, mut high) = (0, 0);
    // SAFETY: writes this thread's stack bounds.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    let mut frames = Vec::with_capacity(crate::crash::MAX_FRAMES);
    crate::crash::unwind_into(context.0, low, high, &mut frames);
    entry_start(frames[1])
}

type Four = extern "system" fn(u64, u64, u64, u64) -> u64;

#[test]
fn a_crash_in_a_noted_function_unwinds_to_its_caller_as_before() {
    set_recorder(record);
    let mut slots = vec![(0u32, whose_caller as *const () as usize)];
    bind(true, &mut slots, vec![(0, "probe.dll!WhoseCaller".into())]).unwrap();
    // SAFETY: the stub has the function's signature: it jumps to it.
    let stubbed: Four = unsafe { std::mem::transmute(slots[0].1) };
    let direct: Four = std::hint::black_box(whose_caller);
    let here = entry_start(
        a_crash_in_a_noted_function_unwinds_to_its_caller_as_before as *const () as u64,
    );
    assert_eq!(
        direct(1, 2, 3, 4),
        here,
        "called straight, the caller is this test"
    );
    assert_eq!(
        stubbed(1, 2, 3, 4),
        here,
        "through the stub too: the stub left no frame"
    );
}

/// Set in the children of the tests below, which bind with the switch as
/// the child's environment has it.
const CHILD: &str = "VICTORY_TRACED_CHILD";

#[test]
fn bound_as_the_switch_says_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let mut slots = vec![(0u32, whose_caller as *const () as usize)];
    wrap(&mut slots, vec![(0, "probe.dll!Switched".into())]).unwrap();
    let stubbed = slots[0].1 != whose_caller as *const () as usize;
    println!("through a stub: {stubbed}");
}

fn bound_with(value: Option<&str>) -> String {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "traced::tests::bound_as_the_switch_says_child",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env_remove("VICTORY_CALLS_TITLE")
        .env_remove("VICTORY_CRASH_LOG");
    if let Some(value) = value {
        child.env("VICTORY_CALLS_TITLE", value);
    }
    String::from_utf8_lossy(&child.output().unwrap().stdout).into_owned()
}

#[test]
fn without_the_switch_no_import_goes_through_a_stub() {
    assert!(bound_with(None).contains("through a stub: false"));
    assert!(bound_with(Some("0")).contains("through a stub: false"));
}

#[test]
fn with_the_switch_imports_go_through_stubs() {
    assert!(bound_with(Some("1")).contains("through a stub: true"));
    assert!(bound_with(Some(" 1 ")).contains("through a stub: true"));
}
