use super::*;

fn names(index: u32) -> Option<&'static str> {
    (index == 7).then_some("xmem.dll!XMemAlloc")
}

fn report(culprit: u32, full: bool) -> String {
    let mut text = String::new();
    write(&mut text, culprit, full, &names).unwrap();
    text
}

/// The block of thread `id` in `text`.
fn block_of(text: &str, id: u32) -> &str {
    let start = text
        .find(&format!("thread {id} "))
        .or_else(|| text.find(&format!("thread {id}:")));
    let start = start.unwrap_or_else(|| panic!("no thread {id}: {text}"));
    let rest = &text[start + 1..];
    &text[start..start + 1 + rest.find("\nthread ").map_or(rest.len(), |e| e + 1)]
}

#[test]
fn notes_of_a_thread_are_listed_newest_last_with_their_names() {
    std::thread::spawn(|| {
        note(What::Submit, 0, [3, 0, 0]);
        note_import(7, 0x40, 0x10, 0);
        note(What::Committed, 0x8007_000E, [1 << 20, 28, 3]);
        let me = thread_id();
        let text = report(me, false);
        let mine = block_of(&text, me);
        let submit = mine.find("submit lists=3").expect(&text);
        let call = mine
            .find("xmem.dll!XMemAlloc rcx=0x40 rdx=0x10 r8=0x0")
            .expect(&text);
        let made = mine
            .find("committed bytes=1048576 format=28 dimension=3 -> 0x8007000e")
            .expect(&text);
        assert!(submit < call && call < made, "{text}");
    })
    .join()
    .unwrap();
}

#[test]
fn an_import_without_a_name_is_named_by_its_number() {
    std::thread::spawn(|| {
        note_import(3, 1, 2, 3);
        let me = thread_id();
        assert!(report(me, false).contains("import #3 rcx=0x1"));
    })
    .join()
    .unwrap();
}

#[test]
fn the_culprit_thread_comes_first() {
    std::thread::spawn(|| {
        note(What::Present, 0, [10, 1, 0]);
        let me = thread_id();
        let text = report(me, false);
        let first = text.lines().find(|l| l.starts_with("thread ")).unwrap();
        assert!(
            first.starts_with(&format!("thread {me} (the one reported)")),
            "{text}"
        );
    })
    .join()
    .unwrap();
}

#[test]
fn imports_do_not_push_the_cards_work_out() {
    std::thread::spawn(|| {
        note(What::Present, 0, [99, 1, 0]);
        for i in 0..(ENTRIES as u64 * 3) {
            note_import(7, i, 0, 0);
        }
        let me = thread_id();
        assert!(block_of(&report(me, false), me).contains("present frame=99"));
    })
    .join()
    .unwrap();
}

#[test]
fn a_thread_that_ends_gives_its_rings_back() {
    let id = std::thread::spawn(|| {
        note(What::Present, 0, [1, 1, 0]);
        note_import(7, 0, 0, 0);
        thread_id()
    })
    .join()
    .unwrap();
    for set in &SETS {
        assert!(
            set.all.iter().all(|r| r.owner() != id),
            "the ended thread's rings are free"
        );
    }
}

#[test]
fn with_full_every_thread_has_all_its_calls() {
    std::thread::spawn(|| {
        for frame in 0..20 {
            note(What::Present, 0, [frame, 1, 0]);
        }
        let id = thread_id();
        std::thread::spawn(move || {
            let (short, full) = (report(0, false), report(0, true));
            assert!(
                full.contains(&format!("thread {id}: 20 of its last 20 calls")),
                "{full}"
            );
            assert!(
                block_of(&short, id).matches("present").count() < 20,
                "{short}"
            );
        })
        .join()
        .unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn shapes_name_every_kind() {
    for what in 1..=What::LAST {
        assert_ne!(show::shape(what).name, "?", "kind {what}");
    }
    assert_eq!(show::shape(0).name, "?");
}

#[cfg(windows)]
#[test]
fn a_threads_first_note_keeps_its_last_error() {
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
    std::thread::spawn(|| {
        // SAFETY: plain calls on this thread's own value.
        unsafe { SetLastError(77) };
        note_import(1, 0, 0, 0);
        note(What::Present, 0, [1, 1, 0]);
        // SAFETY: as above.
        assert_eq!(unsafe { GetLastError() }, 77);
    })
    .join()
    .unwrap();
}
