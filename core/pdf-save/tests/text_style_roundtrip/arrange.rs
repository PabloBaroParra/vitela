//! The alignment and the line spacing of a paragraph (#967) through the same
//! pipeline.

use pdf_document::{Arrange, LineAnchor, Watermark, WatermarkLayer, WatermarkMark};

use super::*;

const LINES: [&str; 3] = ["a first line of it", "a second line of", "it"];

/// Lines so far from one width that the page's own grouping, which a size and
/// a retype go by, tells their edge by the first two.
const UNEVEN: &[u8] = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line that is long) Tj \
    T* (a second one) Tj T* (it) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";

fn to(edge: LineAnchor) -> Arrange {
    Arrange {
        align: Some(edge.into()),
        leading: None,
    }
}

fn apart(leading: f64) -> Arrange {
    Arrange {
        align: None,
        leading: Some(leading),
    }
}

fn arranged(runs: Vec<TextRun>, arrange: Arrange) -> Command {
    let Command::SetTextStyle { texts, .. } = style(runs, None, None) else {
        unreachable!("a text style is one");
    };
    Command::SetTextStyle {
        texts,
        family: None,
        size: None,
        fill: None,
        letter_spacing: None,
        arrange: Some(arrange),
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

/// Every run shown but the word far below: the paragraph, whatever it says.
fn paragraph(session: &Session) -> Vec<TextRun> {
    let mut runs = session.read().text_runs;
    runs.retain(|run| run.text != "far");
    runs
}

fn arrange(session: &mut Session, arrange: Arrange) {
    let command = arranged(paragraph(session), arrange);
    session.try_record(command).expect("it can be arranged");
    agrees(session);
}

/// What the reader is told of the paragraph.
fn reads(session: &Session) -> pdf_edit::ParagraphOffer {
    let selection = Selection {
        runs: paragraph(session),
        ..Selection::default()
    };
    let sources = ImportedSources::none();
    pdf_save::selection_offer_of(&session.document, &session.base, sources, &selection)
        .paragraph
        .expect("a paragraph")
}

fn right(run: &TextRun) -> f64 {
    run.bbox.x + run.bbox.width
}

/// To 1e-6: what is shown, what is saved, and what was asked for.
fn tight(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn an_edge_and_a_spacing_are_shown_and_saved_in_one_step_each() {
    let mut session = open(PARAGRAPH);
    let before = session.read().text_runs;
    let widths = before[..3].iter().map(|run| run.bbox.width);
    let width = widths.fold(0.0, f64::max);
    let mut steps = 0;
    for (edge, part, leading) in [
        (LineAnchor::Right, 1.0, 20.0),
        (LineAnchor::Center, 0.5, 9.5),
        (LineAnchor::Left, 0.0, 14.0),
    ] {
        arrange(&mut session, to(edge));
        arrange(&mut session, apart(leading));
        steps += 2;
        assert_eq!(session.document.pending_edits.undo_depth(), steps);
        for session in [&session, &Session::open(session.save())] {
            for (index, line) in LINES.iter().enumerate() {
                let run = run(session, line);
                let room = width - run.bbox.width;
                assert!(tight(run.bbox.x, 40.0 + part * room), "{edge:?} {line}");
                assert!(tight(baseline(&run), 200.0 - leading * index as f64));
            }
            assert!(tight(baseline(&run(session, "far")), 40.0));
            let read = reads(session);
            assert!(tight(read.leading, leading));
            assert_eq!(LineAnchor::from(read.alignment), edge);
            assert_eq!(read.refusal, None);
        }
    }
    assert_eq!(session.read().text_runs, before, "and back where it was");
    session.undo();
    assert!(tight(baseline(&run(&session, "it")), 200.0 - 19.0));
    session.redo();
    assert_eq!(session.read().text_runs, before);
}

/// The word an edit of one line is made to, whatever it says by now.
fn second(session: &Session) -> Option<TextRun> {
    let runs = paragraph(session);
    runs.into_iter()
        .find(|run| run.text != LINES[0] && run.text != LINES[2])
}

#[test]
fn a_line_is_edited_after_it_was_arranged() {
    for (name, edit) in EDITS {
        for in_the_queue in [false, true] {
            let mut session = open(PARAGRAPH);
            arrange(&mut session, to(LineAnchor::Right));
            arrange(&mut session, apart(20.0));
            let line = second(&session).unwrap();
            let command = edit(&session, line.clone());
            if in_the_queue {
                session.record_in_the_queue(command).expect(name);
            } else {
                session.try_record(command).expect(name);
            }
            agrees(&session);
            match second(&session) {
                None => assert_eq!(name, "delete"),
                Some(now) if name == "move" => {
                    assert!(tight(now.bbox.x, line.bbox.x + 30.0));
                }
                Some(now) => {
                    assert!(tight(now.bbox.x, line.bbox.x), "{name}");
                    assert!(tight(now.bbox.y, line.bbox.y), "{name}");
                }
            }
            session.undo();
            agrees(&session);
            assert_eq!(second(&session), Some(line), "{name}");
        }
    }
}

#[test]
fn a_paragraph_is_arranged_after_a_line_of_it_was_edited() {
    for (name, edit) in EDITS {
        for checkpoint in [false, true] {
            let mut session = open(PARAGRAPH);
            let command = edit(&session, second(&session).unwrap());
            session.try_record(command).expect(name);
            let command = arranged(paragraph(&session), to(LineAnchor::Right));
            // Without the line between them the other two are none.
            if name == "delete" || name == "move" {
                let error = session.record_in_the_queue(command).unwrap_err();
                let refusal = pdf_save::text_style_refusal(&error);
                assert_eq!(refusal, Some(TextStyleRefusal::NotOneParagraph), "{name}");
                continue;
            }
            if checkpoint {
                session.record_after_checkpoint(command);
            } else {
                session.try_record(command).expect(name);
            }
            agrees(&session);
            let runs = paragraph(&session);
            assert_eq!(runs.len(), 3);
            let end = right(&runs[0]);
            assert!(runs.iter().all(|run| tight(right(run), end)), "{name}");
            arrange(&mut session, apart(20.0));
            assert!(tight(reads(&session).leading, 20.0), "{name}");
        }
    }
}

/// The edge the lines are at now is the one a size keeps, also where they are
/// so nearly of one width that they are close to the others too, and so do
/// their letters where a line ends in spaces.
#[test]
fn a_size_keeps_the_edge_the_lines_were_put_to() {
    let near_equal = b"BT /F1 10 Tf 14 TL 40 200 Td (some line) Tj T* (some lines) Tj \
        T* (end) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";
    let spaced = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line that is long) Tj T* (it   ) Tj ET \
        BT /F1 10 Tf 40 40 Td (far) Tj ET";
    for content in [UNEVEN, near_equal, spaced] {
        for (edge, part) in [(LineAnchor::Center, 0.5), (LineAnchor::Right, 1.0)] {
            let mut session = open(content);
            arrange(&mut session, to(edge));
            let at = |run: &TextRun| {
                let spaces = run.text.len() - run.text.trim_end().len();
                let letters = run.bbox.width - spaces as f64 * 0.278 * run.bbox.height;
                run.bbox.x + part * letters
            };
            let kept = at(&paragraph(&session)[0]);
            for size in [15.0, 8.0] {
                let command = style(paragraph(&session), Some(size), None);
                session.try_record(command).expect("takes the size");
                agrees(&session);
                let runs = paragraph(&session);
                assert!(runs.iter().all(|run| tight(at(run), kept)), "{runs:?}");
                assert_eq!(LineAnchor::from(reads(&session).alignment), edge);
                assert!(tight(reads(&session).leading, 1.4 * size));
                arrange(&mut session, apart(1.2 * size));
                arrange(&mut session, apart(1.4 * size));
            }
        }
    }
}

/// Lines that are not all of a paragraph, or keep the rows of a column, take
/// a size as they did.
#[test]
fn a_size_on_other_selections_goes_by_the_page() {
    let columns = b"BT /F1 10 Tf 14 TL 40 200 Td (some lines) Tj T* (end) Tj ET \
        BT /F1 10 Tf 14 TL 160 200 Td (another) Tj T* (one) Tj ET";
    let apart = b"BT /F1 10 Tf 10 TL 40 200 Td (some line) Tj T* (some lines) Tj T* (end) Tj ET";
    for (content, picked) in [
        (&columns[..], ["some lines", "end"]),
        (apart, ["some line", "end"]),
    ] {
        let mut session = open(content);
        let runs: Vec<TextRun> = picked.iter().map(|text| run(&session, text)).collect();
        let expected = pdf_edit::styled_texts(&session.read().text_runs, &runs);
        session.try_record(style(runs, Some(15.0), None)).unwrap();
        let Some(Command::SetTextStyle { texts, .. }) =
            session.document.pending_edits.entries().last()
        else {
            panic!("a text style");
        };
        assert_eq!(texts, &expected);
    }
}

/// What is typed into the line again goes into the edit that was queued
/// before the lines were moved, or after it: never to another place.
#[test]
fn a_line_typed_on_after_it_was_arranged_is_saved_where_it_is_shown() {
    for in_the_queue in [false, true] {
        let record = |session: &mut Session, command| {
            if in_the_queue {
                session.record_in_the_queue(command).expect("takes it");
            } else {
                session.try_record(command).expect("takes it");
            }
            agrees(session);
        };
        let mut session = open(PARAGRAPH);
        for (text, leading) in [("a longer second one", 20.0), ("a", 9.5), ("a third", 14.0)] {
            let retype = Command::ReplaceTextRunContent {
                item: second(&session).unwrap(),
                after: text.to_string(),
            };
            record(&mut session, retype);
            // The line as it is after that.
            let command = arranged(paragraph(&session), apart(leading));
            record(&mut session, command);
            let line = second(&session).unwrap();
            assert_eq!(line.text, text);
            assert!(tight(line.bbox.x, 40.0) && tight(baseline(&line), 200.0 - leading));
        }
    }
}

/// A paragraph retyped whole is wrapped and laid out by the edge its lines
/// have now.
#[test]
fn a_paragraph_retyped_after_it_was_arranged_stays_at_its_edge() {
    let mut session = open(UNEVEN);
    arrange(&mut session, to(LineAnchor::Right));
    arrange(&mut session, apart(20.0));
    let runs = paragraph(&session);
    let end = right(&runs[0]);
    let (document, base) = (&session.document, &session.base);
    let text = "a first line\nof it that goes on\nfor a while";
    let none = ImportedSources::none();
    let retype = pdf_save::retype_text_block_of(document, base, none, &runs, text, false);
    session
        .try_record(retype.unwrap().expect("a batch"))
        .expect("retypes");
    let after = paragraph(&session);
    assert!(after.len() >= 3);
    assert!(after.iter().all(|run| near(right(run), end)), "{after:?}");
    assert!(near(reads(&session).leading, 20.0));
    arrange(&mut session, to(LineAnchor::Left));
}

/// Lines that say the same: at double the spacing the second is where the
/// third was, and at half of it back.
#[test]
fn equal_lines_are_told_apart_wherever_they_land() {
    let content = b"BT /F1 10 Tf 10 TL 40 200 Td 1 0 0 rg (same) Tj T* 0 1 0 rg (same) Tj \
        T* 0 0 1 rg (same) Tj ET 0 g BT /F1 10 Tf 40 40 Td (far) Tj ET";
    for in_the_queue in [false, true] {
        let mut session = open(content);
        for leading in [20.0, 10.0, 20.0, 10.0] {
            let command = arranged(paragraph(&session), apart(leading));
            if in_the_queue {
                session.record_in_the_queue(command).expect("takes it");
            } else {
                session.try_record(command).expect("takes it");
            }
            agrees(&session);
            for session in [&session, &Session::open(session.save())] {
                let runs = paragraph(session);
                let colours = looks(session, &runs)
                    .into_iter()
                    .map(|look| look.1.unwrap());
                let expected = [RED, [0.0, 1.0, 0.0], BLUE];
                assert_eq!(colours.collect::<Vec<_>>(), expected);
                for (index, run) in runs.iter().enumerate() {
                    assert!(tight(baseline(run), 200.0 - leading * index as f64));
                }
            }
        }
        // And one of them alone is still the one that is named.
        let command = style(vec![paragraph(&session).remove(1)], None, Some([0.0; 3]));
        session.try_record(command).expect("takes a colour");
        let looks = looks(&session, &paragraph(&session));
        assert_eq!(
            looks.iter().map(|look| look.1.unwrap()).collect::<Vec<_>>(),
            [RED, [0.0; 3], BLUE]
        );
    }
}

/// Its codes are kept as they are, so a font no letter can be typed in is
/// moved like any other.
#[test]
fn a_composite_font_is_arranged_too() {
    let mut session = open(
        b"BT /F0 10 Tf 14 TL 40 200 Td <0001000200010002> Tj T* <00010002> Tj T* <0001> Tj ET",
    );
    arrange(&mut session, to(LineAnchor::Right));
    arrange(&mut session, apart(20.0));
    let saved = Session::open(session.save());
    let runs = paragraph(&saved);
    assert_eq!(runs.len(), 3);
    assert!(runs.iter().all(|run| tight(right(run), 60.0)), "{runs:?}");
    assert!(tight(baseline(&runs[2]), 160.0));
    assert_eq!(reads(&saved).alignment, pdf_edit::Alignment::Right);
}

/// The left of a text is the reader's: on a turned page that is no longer the
/// left of the page's own content, whichever way the text runs there.
#[test]
fn text_on_a_turned_page_is_refused_and_one_turned_later_is_saved() {
    let reader_level = b"BT /F1 10 Tf 14 TL 0 1 -1 0 200 40 Tm (a first line of it) Tj \
        T* (a second line of) Tj T* (it) Tj ET";
    for rotate in [90, 180, 270] {
        let page = dictionary! { "Rotate" => rotate };
        let mut session = Session::open(file(&[PARAGRAPH], false, page.clone()));
        assert_eq!(reads(&session).refusal, Some(TextStyleRefusal::NotLevel));
        let turned = Session::open(file(&[reader_level], false, page));
        for session in [&mut session, &mut { turned }] {
            let before = session.document.clone();
            let command = arranged(paragraph(session), to(LineAnchor::Right));
            let error = session.record_in_the_queue(command).unwrap_err();
            let refusal = pdf_save::text_style_refusal(&error);
            assert_eq!(refusal, Some(TextStyleRefusal::NotLevel), "{rotate}");
            assert_eq!(session.document, before);
        }
    }

    let mut session = open(PARAGRAPH);
    arrange(&mut session, to(LineAnchor::Right));
    let mut log = std::mem::take(&mut session.document.pending_edits);
    let turn = Command::RotatePage {
        page: FIRST,
        delta_degrees: 90,
    };
    assert!(log.apply(&mut session.document, turn));
    session.document.pending_edits = log;
    agrees(&session);
    let saved = Session::open(session.save());
    let end = right(&run(&saved, LINES[0]));
    assert!(tight(right(&run(&saved, "it")), end));
}

#[test]
fn a_page_sharing_its_content_is_arranged_alone() {
    let mut session = Session::open(file(&[PARAGRAPH, PARAGRAPH], true, dictionary! {}));
    arrange(&mut session, to(LineAnchor::Right));
    let saved = Session::open(session.save());
    assert!(tight(run_on(&saved, SECOND, "it").bbox.x, 40.0));
    assert!(run(&saved, "it").bbox.x > 50.0);
}

/// A stamp is written before what is queued after it, and can come to stand
/// next to a line: that is no reason for the save to fail.
#[test]
fn a_stamp_beside_the_paragraph_does_not_stop_the_save() {
    const STAMP: &str = "a stamp";
    let stamped = |content: &str, layer| {
        let mut session = open(content.as_bytes());
        let watermark = Watermark {
            pages: vec![FIRST],
            mark: WatermarkMark::Text {
                text: STAMP.to_string(),
                font_size: 10.0,
                color: pdf_document::Color { r: 9, g: 9, b: 9 },
            },
            opacity: 1.0,
            rotation_degrees: 0.0,
            layer,
        };
        let mut log = std::mem::take(&mut session.document.pending_edits);
        assert!(log.apply(&mut session.document, Command::AddWatermark(watermark)));
        session.document.pending_edits = log;
        session
    };
    for layer in [WatermarkLayer::UnderContent, WatermarkLayer::OverContent] {
        let page = |x: f64, y: f64| {
            format!(
                "BT /F1 10 Tf 14 TL {x} {y} Td (a first line of it) Tj T* (a second line of) Tj ET"
            )
        };
        let bare = Session::open(stamped(&page(20.0, 200.0), layer).save());
        let (stamp, line) = (run(&bare, STAMP), run(&bare, LINES[0]));
        let x = stamp.bbox.x - line.bbox.width - 2.0;
        let mut session = stamped(&page(x, baseline(&stamp)), layer);
        let lines = |session: &Session| vec![run(session, LINES[0]), run(session, LINES[1])];

        // Once it is in the file, the stamp reads as the end of the line, in
        // its font: without it the lines are not all of the paragraph.
        let mut there = Session::open(session.save());
        let command = arranged(lines(&there), to(LineAnchor::Right));
        let error = there.record_in_the_queue(command).unwrap_err();
        let why = pdf_save::text_style_refusal(&error);
        assert_eq!(why, Some(TextStyleRefusal::NotOneParagraph), "{layer:?}");

        let command = arranged(lines(&session), to(LineAnchor::Right));
        session
            .try_record(command)
            .expect("the stamp is not asked about");
        let saved = lines(&Session::open(session.save()));
        assert!(tight(right(&saved[0]), right(&saved[1])), "{layer:?}");
    }
}

/// The reason is the core's own, nothing is recorded, and no checkpoint is
/// taken to be told the same.
#[test]
fn what_cannot_be_arranged_is_refused_by_name_and_records_nothing() {
    let mut session = open_with_bold(
        b"BT /F1 10 Tf 14 TL 40 200 Td (a first line of it) Tj T* (a second ) Tj \
          /F2 10 Tf (bold ) Tj /F1 10 Tf (line of) Tj T* (it) Tj ET",
    );
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    let queued = restyled(run(&session, "it"), underline);
    session.try_record(queued).unwrap();
    let lines = ["a first line of it", "a second ", "it"];
    let runs: Vec<TextRun> = lines.iter().map(|line| run(&session, line)).collect();
    let before = session.document.clone();
    for (runs, arrange, why) in [
        (
            &runs[..],
            to(LineAnchor::Right),
            TextStyleRefusal::SharedLine,
        ),
        (&runs[..2], apart(20.0), TextStyleRefusal::NotOneParagraph),
        (
            &runs[..1],
            to(LineAnchor::Right),
            TextStyleRefusal::NotOneParagraph,
        ),
    ] {
        let error = session
            .try_record(arranged(runs.to_vec(), arrange))
            .unwrap_err();
        assert!(error.contains(&why.to_string()), "{error}");
        assert_eq!(session.document, before);
    }
}

/// Each line has its own underline, and one goes where another was.
#[test]
fn underlined_lines_that_land_on_one_another_are_shown_as_they_are_saved() {
    let mut session = open(
        b"BT /F1 10 Tf 10 TL 40 200 Td (same) Tj T* (same) Tj T* (same) Tj ET \
          BT /F1 10 Tf 40 40 Td (far) Tj ET",
    );
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    for line in 0..3 {
        let run = paragraph(&session).remove(line);
        session.try_record(restyled(run, underline)).unwrap();
    }
    let mut session = Session::open(session.save());
    assert_eq!(session.read().paths.len(), 3);
    for leading in [20.0, 10.0] {
        arrange(&mut session, apart(leading));
        let saved = Session::open(session.save());
        for (shown, saved) in session.read().paths.iter().zip(saved.read().paths) {
            assert!(tight(shown.bbox.y, saved.bbox.y), "{leading}");
        }
    }
}

/// Spaces at the end of a line are kept, and it is its letters that line up.
#[test]
fn lines_that_end_in_spaces_line_up_in_the_file() {
    let mut session = open(
        b"BT /F1 10 Tf 14 TL 40 200 Td (a first line of it) Tj T* (it   ) Tj ET \
          BT /F1 10 Tf 40 40 Td (far) Tj ET",
    );
    arrange(&mut session, to(LineAnchor::Right));
    let saved = Session::open(session.save());
    let end = right(&run(&saved, LINES[0]));
    let spaces = 3.0 * 2.78;
    assert!(tight(right(&run(&saved, "it   ")) - spaces, end));
}

/// The bottom of the page is asked for where the edit is made.
#[test]
fn a_line_is_not_sent_off_the_page() {
    let content = b"BT /F1 10 Tf 14 TL 40 20 Td (a first line of it) Tj T* (it) Tj ET";
    let mut session = open(content);
    let command = arranged(paragraph(&session), apart(20.0));
    let error = session.record_in_the_queue(command).unwrap_err();
    let why = pdf_save::text_style_refusal(&error);
    assert_eq!(why, Some(TextStyleRefusal::Clipped));
    arrange(&mut session, apart(12.0));
}
