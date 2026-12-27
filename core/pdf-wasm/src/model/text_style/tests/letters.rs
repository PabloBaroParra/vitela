//! The space between the letters of a text.

use super::*;
use pdf_document::LineAnchor;

const LINES: [&str; 3] = ["a first line of it", "a second line of", "it"];
const PARAGRAPH: &[u8] = b"BT /F1 10 Tf 14 TL 72 600 Td (a first line of it) Tj \
    T* (a second line of) Tj T* (it) Tj ET BT /F1 10 Tf 72 300 Td (far) Tj ET";

fn paragraph() -> DocumentModel {
    open(&pdfs::content_document_with(PARAGRAPH))
}

fn letters(points: f64) -> TextStyleChange {
    TextStyleChange {
        letter_spacing: Some(points),
        ..TextStyleChange::default()
    }
}

fn to(align: LineAlign) -> TextStyleChange {
    TextStyleChange {
        align: Some(align),
        ..TextStyleChange::default()
    }
}

fn spacings(model: &DocumentModel, texts: &[&str]) -> Vec<f64> {
    let offer = model.text_offer(0, &ids(model, texts)).expect("reads");
    let runs = offer.expect("the page can say").runs.into_iter();
    runs.map(|run| run.letter_spacing).collect()
}

fn all_near(spacings: &[f64], points: f64) -> bool {
    spacings.iter().all(|now| (now - points).abs() < 1e-6)
}

fn width(model: &DocumentModel, text: &str) -> f64 {
    let id = ids(model, &[text])[0];
    let runs = model.read_page_content(0).unwrap().runs;
    runs.iter().find(|run| run.id == id).unwrap().bbox.width
}

fn is_justified(model: &DocumentModel) -> bool {
    let offer = model.text_offer(0, &ids(model, &LINES)).expect("reads");
    let lines = offer.expect("the page can say").paragraph;
    lines.expect("a paragraph").is_at(LineAlign::Justified)
}

#[test]
fn a_letter_spacing_is_one_step_each_wider_closer_and_none_and_the_save_writes_it() {
    let mut model = open(&pdfs::content_document());
    assert_eq!(spacings(&model, &["Hello"]), [0.0]);
    let before = width(&model, "Hello");
    for (at, points) in [1.5, -0.5, 0.0].into_iter().enumerate() {
        let now = change(&mut model, &["Hello"], letters(points));
        assert_eq!(texts_of(&model, &now), ["Hello"]);
        assert_eq!(steps(&mut model), at + 1);
        for model in [&model, &reopened(&model)] {
            assert!(all_near(&spacings(model, &["Hello"]), points), "{points}");
            let wider = width(model, "Hello") - before;
            assert!((wider - 5.0 * points).abs() < 1e-3, "{points}: {wider}");
        }
    }
    assert!(model.undo());
    assert!(all_near(&spacings(&model, &["Hello"]), -0.5));
}

/// The shell shows a spacing as it was while another size goes in.
#[test]
fn another_size_leaves_the_letter_spacing_as_it_is() {
    let mut model = open(&pdfs::content_document());
    change(&mut model, &["Hello"], letters(1.5));
    change(&mut model, &["Hello"], sized(24.0));
    assert!(all_near(&spacings(&model, &["Hello"]), 1.5));
    // Even where it would be out of range if asked for at that size.
    change(&mut model, &["Hello"], letters(20.0));
    change(&mut model, &["Hello"], sized(6.0));
    assert!(all_near(&spacings(&model, &["Hello"]), 20.0));
}

#[test]
fn a_spacing_out_of_range_for_the_size_is_told_by_name() {
    let mut model = paragraph();
    let far = only_runs(ids(&model, &["far"]));
    for points in [10.1, -2.1, f64::NAN, f64::INFINITY] {
        let refused = model.set_text_style(0, &far, letters(points));
        let refused = refused.unwrap_err();
        assert_eq!(refused.kind, ErrorKind::UnsupportedOperation);
        let why = Some(TextStyleRefusal::LetterSpacingOutOfRange);
        assert_eq!(refused.text_style, why, "{points}");
    }
    assert!(!model.can_undo());
    for points in [10.0, -2.0] {
        change(&mut model, &["far"], letters(points));
        assert!(all_near(&spacings(&model, &["far"]), points));
    }
}

#[test]
fn a_whole_justified_paragraph_stays_so_and_a_line_spaced_alone_ends_it() {
    for points in [0.5, -0.25] {
        let mut model = paragraph();
        change(&mut model, &LINES, to(LineAlign::Justified));
        let now = change(&mut model, &LINES, letters(points));
        assert_eq!(texts_of(&model, &now), LINES);
        assert_eq!(steps(&mut model), 2);
        for model in [&model, &reopened(&model)] {
            assert!(all_near(&spacings(model, &LINES), points));
            assert!(is_justified(model));
        }

        // As the Linux shell's core tests have it: one line is not the paragraph.
        change(&mut model, &LINES[..1], letters(1.0));
        assert!(!is_justified(&model));
        assert!(!is_justified(&reopened(&model)));
        // It can be justified again, or put to an edge.
        change(&mut model, &LINES, to(LineAlign::Justified));
        assert!(is_justified(&model));
        change(&mut model, &LINES, to(LineAlign::To(LineAnchor::Left)));
        assert!(!is_justified(&model));
        assert!(all_near(&spacings(&model, &LINES[..1]), 1.0));
    }
}

/// As on Linux: only its lines are held to the page, not its letters.
#[test]
fn text_may_go_over_its_neighbour_and_off_the_page() {
    let mut model = open(&pdfs::content_document_with(
        b"BT /F1 12 Tf 540 700 Td (near the edge) Tj ET",
    ));
    change(&mut model, &["near the edge"], letters(12.0));
    assert!(all_near(
        &spacings(&reopened(&model), &["near the edge"]),
        12.0
    ));
}
