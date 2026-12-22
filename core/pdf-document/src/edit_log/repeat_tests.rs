//! `Command::RepeatContent`: one clip on many pages (#951), as the log sees
//! it.

use super::*;

fn at(x: f64, y: f64) -> Rect {
    Rect {
        x,
        y,
        width: 50.0,
        height: 20.0,
    }
}

fn clip() -> ContentClip {
    ContentClip {
        pdf: b"%PDF-1.7".to_vec(),
        bbox: at(0.0, 0.0),
        from_encrypted: false,
    }
}

fn onto(places: Vec<(PageId, Rect)>) -> Command {
    Command::RepeatContent {
        clip: clip(),
        places,
    }
}

fn three_pages() -> Document {
    let page = |id| Page::blank(PageId(id), PageSize::A4, Orientation::Portrait);
    Document::with_pages(vec![page(0), page(1), page(2)])
}

#[test]
fn a_repeat_is_one_content_edit_that_no_batch_can_hold() {
    let repeat = onto(vec![(PageId(1), at(1.0, 2.0)), (PageId(2), at(3.0, 4.0))]);
    for command in [repeat.clone(), repeat.inverse()] {
        assert!(command.is_content_edit());
        assert!(!command.is_batchable());
        assert!(!command.is_page_structure_edit());
        assert_eq!(command.inverse().inverse(), command);
    }
    assert_ne!(repeat.inverse(), repeat);
}

#[test]
fn a_repeat_is_one_undo_step_and_leaves_the_model_alone() {
    let mut document = three_pages();
    let untouched = document.clone();
    let mut log = EditLog::new();
    let repeat = onto(vec![(PageId(1), at(1.0, 2.0)), (PageId(2), at(3.0, 4.0))]);

    assert!(log.apply(&mut document, repeat.clone()));
    assert_eq!(log.entries(), std::slice::from_ref(&repeat));
    assert_eq!(document, untouched);
    assert!(log.undo(&mut document));
    assert!(log.entries().is_empty());
    assert!(log.redo(&mut document));
    assert_eq!(log.entries(), [repeat]);
}

#[test]
fn a_repeat_that_could_not_be_written_is_refused() {
    let nowhere = at(f64::NAN, 0.0);
    let mut empty = onto(vec![(PageId(1), at(0.0, 0.0))]);
    if let Command::RepeatContent { clip, .. } = &mut empty {
        clip.pdf.clear();
    }
    let refused = [
        ("no page", onto(Vec::new())),
        ("an unknown page", onto(vec![(PageId(9), at(0.0, 0.0))])),
        (
            "one page twice",
            onto(vec![(PageId(1), at(0.0, 0.0)), (PageId(1), at(9.0, 0.0))]),
        ),
        (
            "nowhere",
            onto(vec![(PageId(1), at(0.0, 0.0)), (PageId(2), nowhere)]),
        ),
        ("an empty clip", empty),
    ];
    for (why, command) in refused {
        let mut document = three_pages();
        let mut log = EditLog::new();
        assert!(!log.apply(&mut document, command), "{why}");
        assert!(log.entries().is_empty(), "{why}");
    }
}

/// Recovery must not write what came out of a protected file, however many
/// pages it was put on.
#[test]
fn a_repeat_of_protected_content_is_known_as_one() {
    let mut document = three_pages();
    let mut log = EditLog::new();
    let mut repeat = onto(vec![(PageId(1), at(0.0, 0.0))]);
    assert!(log.apply(&mut document, repeat.clone()));
    assert!(!log.holds_encrypted_paste());

    if let Command::RepeatContent { clip, .. } = &mut repeat {
        clip.from_encrypted = true;
    }
    assert!(log.apply(&mut document, repeat));
    assert!(log.holds_encrypted_paste());
}

#[test]
fn a_repeat_puts_the_clip_only_on_the_pages_it_names() {
    let repeat = onto(vec![(PageId(1), at(1.0, 2.0)), (PageId(2), at(3.0, 4.0))]);
    assert_eq!(repeat.pasted_on(PageId(2)), Some((&clip(), at(3.0, 4.0))));
    assert_eq!(repeat.pasted_on(PageId(0)), None);
    assert_eq!(repeat.inverse().pasted_on(PageId(2)), None);
    let paste = Command::PasteContent {
        page: PageId(1),
        clip: clip(),
        to: at(1.0, 2.0),
    };
    assert_eq!(paste.pasted_on(PageId(1)), Some((&clip(), at(1.0, 2.0))));
    assert_eq!(paste.pasted_on(PageId(2)), None);
}
