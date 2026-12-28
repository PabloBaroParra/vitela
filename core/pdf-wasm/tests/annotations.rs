//! The `Engine`'s annotation surface against the real pdfium, in a headless
//! browser (B26 T-236). Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::{free_text_layout, stamp_placement, EditCommand, Engine};
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

const YELLOW: u32 = 0xffff00;

/// Every `/Highlight` the saved bytes carry, as its `/Rect`, read back with
/// lopdf — independent of everything the engine does.
fn saved_highlights(bytes: &[u8]) -> Vec<Vec<f32>> {
    let document = lopdf::Document::load_mem(bytes).expect("saved bytes parse");
    document
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter(|dict| {
            dict.get(b"Subtype")
                .and_then(lopdf::Object::as_name)
                .is_ok_and(|subtype| subtype == b"Highlight")
        })
        .map(|dict| {
            dict.get(b"Rect")
                .and_then(lopdf::Object::as_array)
                .expect("a rect")
                .iter()
                .map(|value| value.as_float().expect("a number"))
                .collect()
        })
        .collect()
}

fn open_text(engine: &mut Engine) -> u32 {
    engine
        .open(pdfs::text_document(&["one", "two"]), None)
        .unwrap()
}

#[wasm_bindgen_test]
async fn a_highlight_saves_reopens_with_lopdf_and_its_undo_takes_it_out() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    assert!(engine.annotation_editing_allowed(doc).unwrap());

    let added = engine
        .apply_edit(
            doc,
            &EditCommand::add_highlight(1, 72.0, 690.0, 120.0, 30.0, YELLOW),
        )
        .unwrap();
    assert_eq!(added, Some(0));
    assert!(engine.can_undo(doc).unwrap());
    assert!(
        !engine.preview_stale(doc).unwrap(),
        "the shell draws it; the pixels need no refresh"
    );
    let snapshot = engine.annotations(doc).unwrap();
    assert_eq!(snapshot.len(), 1);
    assert_eq!(
        (snapshot[0].id(), snapshot[0].page(), snapshot[0].kind()),
        (0, 1, "highlight".to_string())
    );
    assert_eq!(snapshot[0].rect(), [72.0, 690.0, 120.0, 30.0]);
    assert_eq!(snapshot[0].color(), Some(YELLOW));

    let saved = engine.save_to_bytes(doc, false).unwrap();
    assert_eq!(saved_highlights(&saved), [vec![72.0, 690.0, 192.0, 720.0]]);
    // The saved file opens, and the highlight is now the file's own.
    let reopened = engine.open(saved, None).unwrap();
    assert_eq!(engine.page_count(reopened).unwrap(), 2);
    assert!(engine.annotations(reopened).unwrap().is_empty());

    assert!(engine.undo(doc).unwrap());
    assert!(engine.annotations(doc).unwrap().is_empty());
    assert!(!engine.preview_stale(doc).unwrap());
    assert!(saved_highlights(&engine.save_to_bytes(doc, false).unwrap()).is_empty());
    assert!(engine.redo(doc).unwrap());
    assert_eq!(engine.annotations(doc).unwrap().len(), 1);
}

#[wasm_bindgen_test]
async fn without_the_annotate_permission_an_annotation_edit_is_edit_not_permitted() {
    let mut engine = engine().await;
    let doc = engine
        .open(
            pdfs::restricted_document(),
            Some(pdfs::USER_PASSWORD.into()),
        )
        .unwrap();
    assert!(!engine.annotation_editing_allowed(doc).unwrap());
    for edit in [
        EditCommand::add_highlight(0, 72.0, 690.0, 120.0, 30.0, YELLOW),
        // The permission is asked before the position.
        EditCommand::add_highlight(9, 72.0, 690.0, 120.0, 30.0, YELLOW),
        EditCommand::duplicate_annotation(0, 10.0, -10.0),
        EditCommand::remove_annotation(0),
    ] {
        let err = engine.apply_edit(doc, &edit).unwrap_err();
        assert_eq!(error_name(err), "EditNotPermitted");
    }
    assert!(!engine.can_undo(doc).unwrap());
    // Reading needs no permission.
    assert!(engine.annotations(doc).unwrap().is_empty());
    assert!(engine.comments(doc).unwrap().is_empty());
}

#[wasm_bindgen_test]
async fn a_duplicate_answers_its_id_and_is_saved_beside_the_original() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    engine
        .apply_edit(
            doc,
            &EditCommand::add_highlight(1, 72.0, 690.0, 120.0, 30.0, YELLOW),
        )
        .unwrap();

    let copy = engine
        .apply_edit(doc, &EditCommand::duplicate_annotation(0, 10.0, -10.0))
        .unwrap();

    assert_eq!(copy, Some(1));
    let mut saved = saved_highlights(&engine.save_to_bytes(doc, false).unwrap());
    saved.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(
        saved,
        [[72.0, 690.0, 192.0, 720.0], [82.0, 680.0, 202.0, 710.0]]
    );
    assert!(engine.undo(doc).unwrap());
    assert_eq!(engine.annotations(doc).unwrap().len(), 1);
}

#[wasm_bindgen_test]
async fn changes_are_steps_and_failures_are_named() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    engine
        .apply_edit(
            doc,
            &EditCommand::add_free_text(
                0,
                72.0,
                600.0,
                120.0,
                40.0,
                "Hello box".into(),
                None,
                None,
                None,
            ),
        )
        .unwrap();
    engine
        .apply_edit(doc, &EditCommand::move_annotation(0, 10.0, -20.0))
        .unwrap();
    engine
        .apply_edit(doc, &EditCommand::retext_annotation(0, "Bye".into()))
        .unwrap();
    // The same text again records nothing.
    assert_eq!(
        engine
            .apply_edit(doc, &EditCommand::retext_annotation(0, "Bye".into()))
            .unwrap(),
        None
    );

    let entry = &engine.annotations(doc).unwrap()[0];
    assert_eq!(entry.kind(), "freeText");
    assert_eq!(entry.rect(), [82.0, 580.0, 120.0, 40.0]);
    assert_eq!(entry.contents(), "Bye");
    // The colour of its text: black, unless it is given another.
    assert_eq!(entry.color(), Some(0));
    let layout = entry.layout().expect("a free-text box has its layout");
    assert_eq!(layout.texts(), ["Bye"]);

    for (edit, name) in [
        (EditCommand::remove_annotation(7), "AnnotationNotFound"),
        (
            EditCommand::duplicate_annotation(7, 10.0, -10.0),
            "AnnotationNotFound",
        ),
        (
            EditCommand::recolor_annotation(0, YELLOW),
            "UnsupportedOperation",
        ),
        (
            EditCommand::add_free_text(
                0,
                72.0,
                600.0,
                120.0,
                40.0,
                "日本".into(),
                None,
                None,
                None,
            ),
            "EncodingGap",
        ),
        (
            EditCommand::add_stamp(0, b"no image".to_vec(), 0.0, 0.0, 10.0, 10.0),
            "InvalidImage",
        ),
        (
            EditCommand::add_highlight(2, 0.0, 0.0, 10.0, 10.0, YELLOW),
            "PageIndexOutOfBounds",
        ),
    ] {
        assert_eq!(error_name(engine.apply_edit(doc, &edit).unwrap_err()), name);
    }

    // Three steps: add, move, retext.
    for _ in 0..3 {
        assert!(engine.undo(doc).unwrap());
    }
    assert!(!engine.can_undo(doc).unwrap());
}

#[wasm_bindgen_test]
async fn a_page_move_moves_the_annotations_and_only_it_stales_the_preview() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    engine
        .apply_edit(
            doc,
            &EditCommand::add_ink(0, vec![10.0, 10.0, 50.0, 80.0], 0x0000ff, None, None, None),
        )
        .unwrap();
    engine
        .apply_edit(doc, &EditCommand::move_pages(0, 1, 1))
        .unwrap();
    assert!(engine.preview_stale(doc).unwrap());
    let ink = &engine.annotations(doc).unwrap()[0];
    assert_eq!((ink.kind(), ink.page()), ("ink".to_string(), 1));
    assert_eq!(ink.points(), [10.0, 10.0, 50.0, 80.0]);
    assert!(ink.rect().is_empty());

    engine.refresh_preview(doc).unwrap();
    assert!(!engine.preview_stale(doc).unwrap());
    assert!(engine.undo(doc).unwrap(), "the page move");
    assert!(engine.preview_stale(doc).unwrap());
    engine.refresh_preview(doc).unwrap();
    assert!(engine.undo(doc).unwrap(), "the ink");
    assert!(!engine.preview_stale(doc).unwrap());
}

#[wasm_bindgen_test]
async fn comments_list_the_files_notes_then_the_sessions() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::commented_document(&["one"]), None)
        .unwrap();
    engine
        .apply_edit(
            doc,
            &EditCommand::add_note(0, 100.0, 100.0, 20.0, 20.0, "Mine".into()),
        )
        .unwrap();

    let comments = engine.comments(doc).unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].contents(), pdfs::FILE_NOTE);
    assert_eq!(
        comments[0].author().as_deref(),
        Some(pdfs::FILE_NOTE_AUTHOR)
    );
    // The file's note is lifted into the model on open, so it has an id
    // too, and the session's note is minted past it.
    assert_eq!(comments[0].annotation_id(), Some(0));
    assert_eq!(comments[0].rect(), [40.0, 600.0, 20.0, 20.0]);
    assert_eq!(comments[1].contents(), "Mine");
    assert_eq!(comments[1].author(), None);
    assert_eq!(comments[1].annotation_id(), Some(1));
}

#[wasm_bindgen_test]
fn the_free_text_and_stamp_geometry_is_the_cores() {
    let layout = free_text_layout("Hello box", 120.0, 30.0, None, None).unwrap();
    assert_eq!(layout.texts(), ["Hello box"]);
    assert!(layout.font_size_pt() > 0.0);
    assert!(!layout.overflow());
    assert_eq!(
        error_name(free_text_layout("日", 120.0, 30.0, None, None).unwrap_err()),
        "EncodingGap"
    );

    assert_eq!(
        stamp_placement(pdfs::PNG_1X1, 100.0, 500.0).unwrap(),
        [100.0, 356.0, 144.0, 144.0]
    );
    assert_eq!(
        error_name(stamp_placement(b"nope", 0.0, 0.0).unwrap_err()),
        "InvalidImage"
    );
}

#[wasm_bindgen_test]
async fn a_stroke_style_crosses_both_ways_and_bad_numbers_are_refused() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    let shape = |width, opacity, dash: Option<&str>| {
        let dash = dash.map(String::from);
        EditCommand::add_shape(0, 72.0, 600.0, 120.0, 40.0, YELLOW, width, opacity, dash)
    };
    engine
        .apply_edit(doc, &shape(Some(4.0), Some(50.0), Some("dashed")))
        .unwrap();
    engine
        .apply_edit(
            doc,
            &EditCommand::restroke_annotation(0, Some(6.0), None, None),
        )
        .unwrap();
    let entry = &engine.annotations(doc).unwrap()[0];
    assert_eq!(entry.stroke_width_pt(), Some(6));
    assert_eq!(entry.stroke_opacity_percent(), Some(50));
    assert_eq!(entry.stroke_dash(), Some("dashed".to_string()));

    for edit in [
        shape(Some(f64::NAN), None, None),
        shape(None, Some(0.0), None),
        shape(None, None, Some("wavy")),
        EditCommand::restroke_annotation(0, Some(1e300), None, None),
    ] {
        let err = engine.apply_edit(doc, &edit).unwrap_err();
        assert_eq!(error_name(err), "UnsupportedOperation");
    }

    // A highlight has no stroke to report.
    engine
        .apply_edit(
            doc,
            &EditCommand::add_highlight(0, 72.0, 690.0, 120.0, 30.0, YELLOW),
        )
        .unwrap();
    let entry = &engine.annotations(doc).unwrap()[1];
    assert_eq!(entry.stroke_width_pt(), None);
    assert_eq!(entry.stroke_dash(), None);
}

#[wasm_bindgen_test]
async fn the_look_of_a_text_box_crosses_both_ways_and_a_bad_one_is_refused() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    let text_box = |font: Option<&str>, size, rgb| {
        let (font, text) = (font.map(String::from), "Hello".to_string());
        EditCommand::add_free_text(0, 72.0, 600.0, 120.0, 40.0, text, font, size, rgb)
    };
    engine
        .apply_edit(doc, &text_box(Some("courier"), Some(18.0), Some(0x1280fe)))
        .unwrap();
    engine
        .apply_edit(
            doc,
            &EditCommand::restyle_free_text(0, None, Some(20.5), None),
        )
        .unwrap();
    let entry = &engine.annotations(doc).unwrap()[0];
    assert_eq!(entry.font(), Some("courier".to_string()));
    assert_eq!(entry.text_size_pt(), Some(20.5));
    assert_eq!(entry.color(), Some(0x1280fe));

    for (edit, name) in [
        (text_box(Some("wavy"), None, None), "UnsupportedOperation"),
        (text_box(None, Some(f64::NAN), None), "UnsupportedOperation"),
        (
            EditCommand::restyle_free_text(0, None, Some(400.0), None),
            "TextBoxTooNarrow",
        ),
        (
            EditCommand::restyle_free_text(0, None, Some(116.0), None),
            "TextBoxNoRoom",
        ),
        (text_box(None, Some(400.0), None), "TextBoxTooNarrow"),
    ] {
        let err = engine.apply_edit(doc, &edit).unwrap_err();
        assert_eq!(error_name(err), name);
    }
}

/// Pixels that are strongly yellow (blue well below red and green).
fn yellow_pixels(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|[r, g, b, _]| *r > 200 && *g > 200 && *b < 120)
        .count()
}

#[wasm_bindgen_test]
async fn a_render_leaves_out_the_files_annotations_only_when_asked() {
    let mut engine = engine().await;
    let doc = open_text(&mut engine);
    engine
        .apply_edit(
            doc,
            &EditCommand::add_highlight(0, 72.0, 90.0, 120.0, 30.0, YELLOW),
        )
        .unwrap();
    let saved = engine.save_to_bytes(doc, false).unwrap();
    // Reopened, the highlight is the file's own: pdfium paints it.
    let file = engine.open(saved, None).unwrap();
    let mut yellow = |hide| {
        yellow_pixels(
            &engine
                .render_page(file, 0, 72, false, hide)
                .unwrap()
                .take_rgba(),
        )
    };
    let shown = yellow(None);
    assert!(shown > 1_000, "{shown} yellow pixels");
    assert_eq!(yellow(Some(true)), 0);
    assert_eq!(yellow(Some(false)), shown, "and back");

    let resaved = engine.save_to_bytes(file, false).unwrap();
    assert_eq!(saved_highlights(&resaved).len(), 1, "a save keeps it");
}

#[wasm_bindgen_test]
async fn a_render_without_annotations_keeps_the_form_fields() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::ACROFORM.to_vec(), None).unwrap();
    let shown = engine
        .render_page(doc, 0, 72, false, None)
        .unwrap()
        .take_rgba();
    let hidden = engine
        .render_page(doc, 0, 72, false, Some(true))
        .unwrap()
        .take_rgba();
    assert!(shown == hidden, "form fields are form data, still drawn");
}

/// What a review summary needs of each comment crosses to JavaScript whole.
#[wasm_bindgen_test]
async fn comment_threads_carry_replies_colour_dates_and_whether_they_are_resolved() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::reviewed_document(&["one", "two"]), None)
        .unwrap();
    engine
        .apply_edit(
            doc,
            &EditCommand::add_note(1, 72.0, 600.0, 20.0, 20.0, "Mine".into()),
        )
        .unwrap();

    let threads = engine.comment_threads(doc).unwrap();
    let [reviewed, mine] = &threads[..] else {
        panic!("{} threads", threads.len());
    };
    assert_eq!((reviewed.page(), reviewed.resolved()), (0, true));
    assert_eq!(reviewed.status().as_deref(), Some("Completed"));
    assert_eq!(reviewed.rect(), [40.0, 600.0, 20.0, 20.0]);
    assert_eq!(reviewed.subtype(), "Highlight");
    assert_eq!(reviewed.contents(), "Check the totals");
    assert_eq!(reviewed.author().as_deref(), Some("Ana"));
    // As the file writes it: its last change.
    assert_eq!(reviewed.file_date().as_deref(), Some("D:20261213"));
    // When it was written, not when it was last changed.
    assert_eq!(reviewed.date().as_deref(), Some("D:20261210090500Z"));
    assert_eq!(reviewed.color(), Some(0xffe600));
    let replies = reviewed.replies();
    assert_eq!(replies.len(), 1, "the review state is no reply");
    assert_eq!(replies[0].contents(), "Fixed");
    assert_eq!(replies[0].author().as_deref(), Some("Ben"));
    assert_eq!(
        replies[0].file_date().as_deref(),
        Some("D:20261211090500+01'00'")
    );
    assert_eq!(
        replies[0].date().as_deref(),
        Some("D:20261211090500+01'00'")
    );

    let listed: Vec<_> = reviewed.listed().iter().map(|row| row.contents()).collect();
    assert_eq!(
        listed,
        ["Check the totals", "Fixed", "Completed set by Ben"],
        "the review state's text is a row of `comments`"
    );

    assert_eq!((mine.page(), mine.resolved()), (1, false));
    assert_eq!(mine.status(), None);
    let ids: Vec<_> = engine
        .comments(doc)
        .unwrap()
        .iter()
        .map(|row| row.annotation_id())
        .collect();
    assert_eq!(
        [reviewed.annotation_id(), mine.annotation_id()],
        [ids[0], ids[ids.len() - 1]]
    );
    assert!(mine.annotation_id().is_some());
    assert_eq!((mine.subtype().as_str(), mine.color()), ("Text", None));
    assert_eq!((mine.author(), mine.date()), (None, None));
    assert!(mine.replies().is_empty());

    assert!(engine.close(doc));
    assert_eq!(
        error_name(engine.comment_threads(doc).unwrap_err()),
        "DocumentNotFound"
    );
}
