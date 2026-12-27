//! The alignment and the line spacing of a paragraph.

use super::*;
use crate::model::PageEdit;
use pdf_document::LineAnchor;
use pdf_edit::ParagraphOffer;

const LEFT: LineAlign = LineAlign::To(LineAnchor::Left);
const CENTER: LineAlign = LineAlign::To(LineAnchor::Center);
const RIGHT: LineAlign = LineAlign::To(LineAnchor::Right);
const JUSTIFIED: LineAlign = LineAlign::Justified;

const LINES: [&str; 3] = ["a first line of it", "a second line of", "it"];
const PARAGRAPH: &[u8] = b"BT /F1 10 Tf 14 TL 72 600 Td (a first line of it) Tj \
    T* (a second line of) Tj T* (it) Tj ET BT /F1 10 Tf 72 300 Td (far) Tj ET";

fn paragraph() -> DocumentModel {
    open(&pdfs::content_document_with(PARAGRAPH))
}

fn to(align: LineAlign) -> TextStyleChange {
    TextStyleChange {
        align: Some(align),
        ..TextStyleChange::default()
    }
}

fn apart(leading: f64) -> TextStyleChange {
    TextStyleChange {
        leading: Some(leading),
        ..TextStyleChange::default()
    }
}

fn read(model: &DocumentModel, texts: &[&str]) -> Option<ParagraphOffer> {
    let offer = model.text_offer(0, &ids(model, texts)).expect("reads");
    offer.expect("the page can say").paragraph
}

fn lines(model: &DocumentModel) -> ParagraphOffer {
    read(model, &LINES).expect("a paragraph")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// Asks for `asked` and gives back why it was refused; nothing is recorded.
fn refused(model: &mut DocumentModel, texts: &[&str], asked: TextStyleChange) -> EngineError {
    let members = only_runs(ids(model, texts));
    let refused = model.set_text_style(0, &members, asked).unwrap_err();
    assert!(!model.can_undo());
    assert_eq!(refused.kind, ErrorKind::UnsupportedOperation);
    refused
}

#[test]
fn only_a_whole_paragraph_of_several_lines_says_how_its_lines_are() {
    let model = paragraph();
    let offer = lines(&model);
    assert!(near(offer.leading, 14.0) && offer.is_evenly_spaced());
    assert!(offer.is_at(LEFT) && !offer.is_at(CENTER) && !offer.is_at(JUSTIFIED));
    assert_eq!(offer.refusal, None);
    assert_eq!(read(&model, &LINES[..1]), None);
    assert_eq!(read(&model, &["far"]), None);
}

#[test]
fn an_alignment_and_a_spacing_are_one_step_each_and_the_save_writes_them() {
    let mut model = paragraph();
    for align in [CENTER, RIGHT, JUSTIFIED] {
        let now = change(&mut model, &LINES, to(align));
        assert_eq!(texts_of(&model, &now), LINES);
        assert!(lines(&model).is_at(align), "{align:?}");
        assert!(lines(&reopened(&model)).is_at(align), "{align:?}");
        assert_eq!(steps(&mut model), 1);
        assert!(model.undo());
        assert!(lines(&model).is_at(LEFT) && !lines(&model).is_at(align));
    }
    change(&mut model, &LINES, to(CENTER));
    let now = change(&mut model, &LINES, apart(20.0));
    assert_eq!(texts_of(&model, &now), LINES);
    assert_eq!(steps(&mut model), 2);
    let saved = lines(&reopened(&model));
    assert!(near(saved.leading, 20.0) && saved.is_at(CENTER));
    assert!(model.undo());
    assert!(near(lines(&model).leading, 14.0) && lines(&model).is_at(CENTER));
}

/// As the Linux shell's core tests: justify and back, from the queue and from
/// a file that has it.
#[test]
fn justified_lines_go_back_to_where_they_were() {
    let mut model = paragraph();
    let boxes = |model: &DocumentModel| {
        let runs = model.read_page_content(0).unwrap().runs;
        runs.iter().map(|run| run.bbox.width).collect::<Vec<_>>()
    };
    let before = boxes(&model);
    change(&mut model, &LINES, to(JUSTIFIED));
    let filled = boxes(&model);
    assert!(filled[0] > before[0] + 1.0, "{filled:?}");
    assert!(near(filled[0], filled[1]), "from edge to edge");
    assert!(near(filled[2], before[2]), "the last line is not filled");
    let mut saved = reopened(&model);
    for model in [&mut model, &mut saved] {
        assert!(!lines(model).is_at(LEFT), "it would still take that back");
        change(model, &LINES, to(LEFT));
        assert!(!lines(model).is_at(JUSTIFIED));
        assert!(boxes(model).iter().zip(&before).all(|(a, b)| near(*a, *b)));
    }
}

#[test]
fn another_size_keeps_a_paragraph_justified_and_scales_its_spacing_in_one_step() {
    let mut model = paragraph();
    change(&mut model, &LINES, to(JUSTIFIED));
    change(&mut model, &LINES, sized(15.0));
    assert_eq!(steps(&mut model), 2);
    for model in [&model, &reopened(&model)] {
        assert!(lines(model).is_at(JUSTIFIED));
        assert!(near(lines(model).leading, 21.0));
    }
    assert!(model.undo());
    assert!(lines(&model).is_at(JUSTIFIED) && near(lines(&model).leading, 14.0));
}

#[test]
fn uneven_lines_are_told_and_evened_by_their_own_average() {
    let mut model = open(&pdfs::content_document_with(
        b"BT /F1 12 Tf 100 700 Td (some lines) Tj 0 -15 Td (of it) Tj 0 -14 Td (last) Tj ET",
    ));
    let texts = ["some lines", "of it", "last"];
    let offer = read(&model, &texts).unwrap();
    assert!(near(offer.leading, 14.5) && !offer.is_evenly_spaced());
    change(&mut model, &texts, apart(14.5));
    let offer = read(&model, &texts).unwrap();
    assert!(near(offer.leading, 14.5) && offer.is_evenly_spaced());
}

#[test]
fn a_reason_known_only_on_trying_is_told_by_name() {
    let mut model = paragraph();
    for leading in [8.9, 24.1, f64::NAN] {
        let error = refused(&mut model, &LINES, apart(leading));
        let why = Some(TextStyleRefusal::SpacingOutOfRange);
        assert_eq!(error.text_style, why, "{leading}");
    }
    let error = refused(&mut model, &LINES[..1], to(CENTER));
    assert_eq!(error.text_style, Some(TextStyleRefusal::NotOneParagraph));
    let error = refused(&mut model, &["far"], sized(5000.0));
    assert_eq!(error.text_style, Some(TextStyleRefusal::SizeOutOfRange));

    let mut low = open(&pdfs::content_document_with(
        b"BT /F1 10 Tf 14 TL 72 20 Td (a first line of it) Tj T* (it) Tj ET",
    ));
    let error = refused(&mut low, &[LINES[0], "it"], apart(23.0));
    assert_eq!(error.text_style, Some(TextStyleRefusal::Clipped));
}

#[test]
fn a_turned_page_says_so_and_refuses() {
    let mut model = paragraph();
    let turn = PageEdit::Rotate {
        from: 0,
        count: 1,
        delta_degrees: 90,
    };
    model.apply_edit(turn).expect("turns");
    let now = ids(&model, &LINES);
    let offer = model.text_offer(0, &now).unwrap().unwrap().paragraph;
    assert_eq!(offer.unwrap().refusal, Some(TextStyleRefusal::NotLevel));
    let asked = model.set_text_style(0, &only_runs(now), to(CENTER));
    let why = asked.unwrap_err().text_style;
    assert_eq!(why, Some(TextStyleRefusal::NotLevel));
}
