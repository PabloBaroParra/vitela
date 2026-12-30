//! The letter spacing of text and justified paragraphs (#970) through the same
//! pipeline.

use pdf_document::{Arrange, LineAlign, LineAnchor};

use super::*;

const LINES: [&str; 3] = ["a first line of it", "a second line of", "it"];
const LONG: &str = "a first line that is long";
const JUSTIFIED: LineAlign = LineAlign::Justified;
const LEFT: LineAlign = LineAlign::To(LineAnchor::Left);

/// [`PARAGRAPH`] in a font of two bytes a letter, `AB` for each word.
const COMPOSITE: &[u8] = b"BT /F0 10 Tf 14 TL 40 200 Td \
    <0001000200030001000200010001> Tj T* <0001000200030001000200010003> Tj T* <00010002> Tj ET \
    BT /F1 10 Tf 40 40 Td (far) Tj ET";

/// One change of `runs`.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    size: Option<f64>,
    letters: Option<f64>,
    align: Option<LineAlign>,
}

fn letters(points: f64) -> Asked {
    Asked {
        letters: Some(points),
        ..Asked::default()
    }
}

fn to(align: LineAlign) -> Asked {
    Asked {
        align: Some(align),
        ..Asked::default()
    }
}

fn changed(runs: Vec<TextRun>, asked: Asked) -> Command {
    let Command::SetTextStyle { texts, .. } = style(runs, None, None) else {
        unreachable!("a text style is one");
    };
    Command::SetTextStyle {
        texts,
        family: None,
        size: asked.size,
        fill: None,
        letter_spacing: asked.letters,
        arrange: asked.align.map(|align| Arrange {
            align: Some(align),
            leading: None,
        }),
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

/// Every run shown but the word far below.
fn paragraph(session: &Session) -> Vec<TextRun> {
    let mut runs = session.read().text_runs;
    runs.retain(|run| run.text != "far");
    runs
}

fn change(session: &mut Session, asked: Asked) {
    let command = changed(paragraph(session), asked);
    session.try_record(command).expect("it takes it");
    agrees_tightly(session);
}

/// [`agrees`], with every box to 1e-6.
fn agrees_tightly(session: &Session) {
    agrees(session);
    let saved = Session::open(session.save()).read();
    let boxes = |runs: &[TextRun]| {
        let mut boxes: Vec<_> = (runs.iter())
            .map(|run| (run.text.clone(), run.bbox))
            .collect();
        boxes.sort_by(|a, b| {
            let key = |bbox: Rect| (-bbox.y.round(), bbox.x);
            key(a.1).partial_cmp(&key(b.1)).unwrap()
        });
        boxes
    };
    let shown = session.read();
    for ((text, a), (_, b)) in (boxes(&shown.text_runs).iter()).zip(boxes(&saved.text_runs)) {
        assert!(tight(a.x, b.x) && tight(a.width, b.width), "{text}");
        assert!(tight(a.y, b.y) && tight(a.height, b.height), "{text}");
    }
}

fn offer(session: &Session) -> pdf_save::SelectionOffer {
    let selection = Selection {
        runs: paragraph(session),
        ..Selection::default()
    };
    let sources = ImportedSources::none();
    pdf_save::selection_offer_of(&session.document, &session.base, sources, &selection)
}

fn is_justified(session: &Session) -> bool {
    offer(session).paragraph.expect("a paragraph").justified
}

/// The letter spacing the reader is told of the run that says `text`.
fn spacing(session: &Session, text: &str) -> f64 {
    let runs = paragraph(session);
    let at = runs.iter().position(|run| run.text == text).unwrap();
    offer(session).text.unwrap()[at].letter_spacing
}

fn right(run: &TextRun) -> f64 {
    run.bbox.x + run.bbox.width
}

fn tight(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The word an edit of one line is made to, whatever it says by now.
fn second(session: &Session) -> Option<TextRun> {
    let runs = paragraph(session);
    runs.into_iter()
        .find(|run| run.text != LINES[0] && run.text != LINES[2])
}

#[test]
fn a_letter_spacing_is_shown_saved_and_taken_back() {
    for (content, word, count) in [
        (HELLO, "Hello", 5.0),
        (
            b"q BT /F1 12 Tf 80 Tz 40 200 Td [(Hel) -20 (lo)] TJ ( world) Tj ET Q",
            "Hello",
            5.0,
        ),
        (
            b"BT /F1 12 Tf 14 TL 40 214 Td 1 2 (Hello) \" ( world) Tj ET",
            "Hello",
            5.0,
        ),
        (
            b"BT /F0 12 Tf 40 200 Td <00010002> Tj /F1 12 Tf ( world) Tj ET",
            "AB",
            2.0,
        ),
    ] {
        let mut session = open(content);
        let before = session.read().text_runs;
        let had = spacing(&session, word);
        for points in [1.5, -0.5, 0.0, had] {
            let command = changed(vec![run(&session, word)], letters(points));
            session.try_record(command).expect("takes it");
            agrees_tightly(&session);
            for session in [&session, &Session::open(session.save())] {
                let now = run(session, word);
                let longer = count * (points - had);
                assert!(tight(now.bbox.width, before[0].bbox.width + longer));
                assert!(tight(spacing(session, word), points));
                assert!(same(run(session, " world").bbox, before[1].bbox));
            }
        }
        for _ in 0..3 {
            session.undo();
            agrees_tightly(&session);
        }
        assert!(tight(spacing(&session, word), 1.5));
        session.redo();
        assert!(tight(spacing(&session, word), -0.5));
    }
}

#[test]
fn a_paragraph_is_justified_shown_saved_and_taken_back() {
    for content in [PARAGRAPH, COMPOSITE] {
        let mut session = open(content);
        let before = session.read().text_runs;
        assert!(!is_justified(&session));
        change(&mut session, to(JUSTIFIED));
        assert_eq!(session.document.pending_edits.undo_depth(), 1);
        for session in [&session, &Session::open(session.save())] {
            assert!(is_justified(session));
            let runs = paragraph(session);
            // A space at the end of a line, half an em here, is not seen.
            let end = |run: &TextRun| right(run) - 5.0 * f64::from(run.text.ends_with(' '));
            assert!(tight(end(&runs[0]), end(&runs[1])), "{runs:?}");
            let longer = |at: usize| runs[at].bbox.width - before[at].bbox.width;
            assert!(longer(0).max(longer(1)) > 1.0);
        }
        // From the queue, and from a file that has it.
        let mut reopened = Session::open(session.save());
        for session in [&mut session, &mut reopened] {
            change(session, to(LEFT));
            assert!(!is_justified(session));
            for (now, before) in session.read().text_runs.iter().zip(&before) {
                assert!(same(now.bbox, before.bbox), "{}", now.text);
            }
        }
        session.undo();
        assert!(is_justified(&session));
        session.undo();
        assert!(!is_justified(&session));
        session.redo();
        agrees_tightly(&session);
        assert!(is_justified(&session));
    }
}

/// Whatever is done to a line of it, the page shown is the page saved, and
/// one undo is one step.
#[test]
fn a_line_is_edited_after_it_was_spaced_or_justified() {
    for asked in [letters(1.5), to(JUSTIFIED)] {
        for (name, edit) in EDITS {
            for (in_the_queue, written_first) in [(false, false), (true, false), (false, true)] {
                let mut session = open(PARAGRAPH);
                change(&mut session, asked);
                if written_first {
                    session = Session::open(session.save());
                }
                let line = second(&session).unwrap();
                let command = edit(&session, line.clone());
                if in_the_queue {
                    session.record_in_the_queue(command).expect(name);
                } else {
                    session.try_record(command).expect(name);
                }
                agrees_tightly(&session);
                if name == "retype" {
                    // "Howdy", as wide as in a file that never was changed,
                    // but for what is between its letters.
                    let mut plain = open(PARAGRAPH);
                    let command = edit(&plain, second(&plain).unwrap());
                    plain.try_record(command).unwrap();
                    let width = |session: &Session| second(session).unwrap().bbox.width;
                    let longer = 5.0 * asked.letters.unwrap_or(0.0);
                    assert!(tight(width(&session), width(&plain) + longer), "{asked:?}");
                }
                session.undo();
                agrees_tightly(&session);
                assert_eq!(second(&session), Some(line), "{name}");
            }
        }
    }
}

#[test]
fn a_line_is_spaced_or_justified_after_it_was_edited() {
    for (name, edit) in EDITS {
        for asked in [letters(1.5), to(JUSTIFIED)] {
            for checkpoint in [false, true] {
                let mut session = open(PARAGRAPH);
                let command = if name == "retype" {
                    Command::ReplaceTextRunContent {
                        item: second(&session).unwrap(),
                        after: "a third line it".to_string(),
                    }
                } else {
                    edit(&session, second(&session).unwrap())
                };
                session.try_record(command).expect(name);
                let command = changed(paragraph(&session), asked);
                // Without the line between them the other two are none.
                if asked.align.is_some() && (name == "delete" || name == "move") {
                    let error = session.record_in_the_queue(command).unwrap_err();
                    let refusal = pdf_save::text_style_refusal(&error);
                    assert_eq!(refusal, Some(TextStyleRefusal::NotOneParagraph));
                    continue;
                }
                if checkpoint {
                    session.record_after_checkpoint(command);
                } else {
                    session.try_record(command).expect(name);
                }
                agrees_tightly(&session);
                match asked.align {
                    Some(_) => assert!(is_justified(&session), "{name}"),
                    None => assert!(tight(spacing(&session, LINES[0]), 1.5), "{name}"),
                }
                assert!(pdf_save::checkpoint::undo(&mut session));
                agrees_tightly(&session);
                assert!(pdf_save::checkpoint::redo(&mut session));
                agrees_tightly(&session);
            }
        }
    }
}

/// In whatever order, and with the size: once it is taken back the lines are
/// those of a file that was only given the size and the spacing.
#[test]
fn every_order_ends_the_same() {
    let size = Asked {
        size: Some(14.0),
        ..Asked::default()
    };
    let mut plain = open(PARAGRAPH);
    change(&mut plain, size);
    change(&mut plain, letters(0.5));
    let wanted: Vec<f64> = (paragraph(&plain).iter()).map(|r| r.bbox.width).collect();
    let right = to(LineAlign::To(LineAnchor::Right));
    for steps in [
        &[letters(0.5), size, right, to(JUSTIFIED), to(LEFT)][..],
        &[to(JUSTIFIED), size, letters(0.5), to(LEFT)],
        &[size, to(JUSTIFIED), to(LEFT), letters(0.5)],
        &[to(JUSTIFIED), letters(0.5), to(JUSTIFIED), size, to(LEFT)],
    ] {
        for save_between in [false, true] {
            let mut session = open(PARAGRAPH);
            for step in steps {
                change(&mut session, *step);
                if save_between {
                    session = Session::open(session.save());
                }
            }
            for (run, wanted) in paragraph(&session).iter().zip(&wanted) {
                assert!(near(run.bbox.width, *wanted), "{steps:?}");
                assert!(near(run.bbox.x, 40.0), "{steps:?}");
            }
            if !save_between {
                assert_eq!(session.document.pending_edits.undo_depth(), steps.len());
                steps.iter().for_each(|_| session.undo());
                assert_eq!(paragraph(&session), paragraph(&open(PARAGRAPH)));
            }
        }
    }
}

/// What is typed into a paragraph is wrapped with its letters as far apart as
/// they are, and a justified one to its width.
#[test]
fn a_paragraph_retyped_whole_is_as_wide_as_it_was() {
    let text = "a first line of it that goes on for quite a while longer than it did";
    for asked in [letters(1.0), to(JUSTIFIED)] {
        for written_first in [false, true] {
            let mut session = open(PARAGRAPH);
            change(&mut session, asked);
            if written_first {
                session = Session::open(session.save());
            }
            let runs = paragraph(&session);
            let end = runs.iter().map(right).fold(0.0, f64::max);
            let none = ImportedSources::none();
            let (document, base) = (&session.document, &session.base);
            let retype = pdf_save::retype_text_block_of(document, base, none, &runs, text, false);
            session.try_record(retype.unwrap().unwrap()).unwrap();
            agrees_tightly(&session);
            let after = paragraph(&session);
            assert!(after.len() > 3);
            assert!(after.iter().all(|run| right(run) <= end + 1.0), "{after:?}");
            // No line has room for the word the next one begins with.
            let points = asked.letters.unwrap_or(0.0);
            for pair in after.windows(2) {
                let word = pair[1].text.split(' ').next().unwrap();
                let word = format!("BT /F1 10 Tf 40 200 Td ( {word}) Tj ET");
                let word = open(word.as_bytes()).read().text_runs.remove(0);
                let width = word.bbox.width + word.text.len() as f64 * points;
                assert!(right(&pair[0]) + width > end, "{pair:?}");
            }
            assert!(near(spacing(&session, &after[0].text), points));
        }
    }
}

/// A second line filled with `Tw` by whoever wrote the file.
const BY_THE_FILE: &[u8] = b"BT /F1 10 Tf 14 TL 40 200 Td (a longer first line) Tj \
    T* 4.72 Tw (a shorter once) Tj 0 Tw T* (an end) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";

/// Taken back and typed again, a line has no wide spaces left, in the page
/// shown and in the file.
#[test]
fn a_line_the_file_justified_is_taken_back_and_typed_again() {
    let text = "to be or so";
    let mut plain = open(b"BT /F1 10 Tf 40 200 Td (to be or so) Tj ET");
    let wanted = run(&plain, text).bbox.width;
    change(&mut plain, letters(1.0));
    let spaced = run(&plain, text).bbox.width;
    for (steps, wanted) in [
        (&[to(LEFT)][..], wanted),
        (&[letters(1.0)], spaced),
        (&[letters(1.0), to(JUSTIFIED), to(LEFT)], spaced),
        (&[letters(1.0), letters(0.0), to(LEFT)], wanted),
    ] {
        for (in_the_queue, written_first) in [(false, false), (true, false), (false, true)] {
            let mut session = open(BY_THE_FILE);
            assert!(is_justified(&session));
            for step in steps {
                change(&mut session, *step);
            }
            if written_first {
                session = Session::open(session.save());
            }
            let retype = Command::ReplaceTextRunContent {
                item: run(&session, "a shorter once"),
                after: text.to_string(),
            };
            if in_the_queue {
                session.record_in_the_queue(retype).unwrap();
            } else {
                session.try_record(retype).unwrap();
            }
            agrees_tightly(&session);
            assert!(tight(run(&session, text).bbox.width, wanted), "{steps:?}");
        }
    }
}

/// Typed again after it was spaced, a run is as wide as its own scale has
/// it: `Tz`, or a matrix wider than it is high.
#[test]
fn a_run_of_another_width_is_retyped_before_and_after_it_is_spaced() {
    for content in [
        &b"BT /F1 12 Tf 80 Tz 40 200 Td (Hello) Tj ET"[..],
        b"BT /F1 1 Tf 18 0 0 12 40 200 Tm (Hello) Tj ET",
        b"q 1.5 0 0 1 0 0 cm BT /F1 12 Tf 40 200 Td (Hello) Tj ET Q",
    ] {
        let mut session = open(content);
        let texts = ["Hello", "Howdy", "Hey", "Hi there"];
        for pair in texts.windows(2) {
            let retype = Command::ReplaceTextRunContent {
                item: run(&session, pair[0]),
                after: pair[1].to_string(),
            };
            session.record_in_the_queue(retype).unwrap();
            agrees_tightly(&session);
            let command = changed(vec![run(&session, pair[1])], letters(1.0));
            session.record_in_the_queue(command).unwrap();
            agrees_tightly(&session);
        }
    }
}

/// A size and a letter spacing keep a justified paragraph justified, as the
/// one step they are, and the queue says so.
#[test]
fn a_justified_paragraph_stays_so_in_one_step() {
    let size = Asked {
        size: Some(14.0),
        ..Asked::default()
    };
    for content in [PARAGRAPH, BY_THE_FILE] {
        for asked in [size, letters(1.0), letters(-0.5)] {
            let mut session = open(content);
            change(&mut session, to(JUSTIFIED));
            let before = session.read().text_runs;
            change(&mut session, asked);
            assert!(is_justified(&session), "{asked:?}");
            assert!(is_justified(&Session::open(session.save())), "{asked:?}");
            let last = session.document.pending_edits.entries().last();
            let Some(Command::SetTextStyle { arrange, .. }) = last else {
                panic!("a text style");
            };
            assert_eq!(arrange.and_then(|a| a.align), Some(JUSTIFIED));
            assert_eq!(session.document.pending_edits.undo_depth(), 2);
            session.undo();
            assert_eq!(session.read().text_runs, before);
        }
    }
    // One line of it is not the paragraph, and takes it alone.
    let mut session = open(PARAGRAPH);
    change(&mut session, to(JUSTIFIED));
    let command = changed(vec![run(&session, LINES[0])], letters(1.0));
    session.try_record(command).unwrap();
    agrees_tightly(&session);
    assert!(!is_justified(&session));
    change(&mut session, to(LEFT));
    let plain = open(PARAGRAPH);
    let width = |session: &Session, at: usize| run(session, LINES[at]).bbox.width;
    assert!(tight(width(&session, 0), width(&plain, 0) + 18.0));
    assert!(tight(width(&session, 1), width(&plain, 1)));
}

/// Where it cannot be filled again it is changed all the same, and what
/// filled it, this crate's or the file's, still comes off.
#[test]
fn a_justified_paragraph_that_cannot_stay_so_is_changed_all_the_same() {
    let bare = b"BT /F1 10 Tf 14 TL 40 200 Td (a longer first line) Tj \
        T* (a shorter once) Tj T* (an end) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";
    let mut plain = open(bare);
    change(&mut plain, letters(9.0));
    for (content, steps) in [(&bare[..], 3), (BY_THE_FILE, 2)] {
        let mut session = open(content);
        if content != BY_THE_FILE {
            change(&mut session, to(JUSTIFIED));
        }
        assert!(is_justified(&session));
        change(&mut session, letters(9.0));
        assert!(!is_justified(&session));
        change(&mut session, to(LEFT));
        assert_eq!(session.document.pending_edits.undo_depth(), steps);
        for (now, plain) in paragraph(&session).iter().zip(paragraph(&plain)) {
            assert!(tight(now.bbox.width, plain.bbox.width));
        }
    }
}

/// The text as pdfium reads it: two words of a line that was filled still
/// have one space between them, and are found with it.
#[test]
fn words_of_a_justified_line_are_found_with_one_space() {
    for content in [PARAGRAPH, BY_THE_FILE, WIDE] {
        let mut session = open(content);
        let texts: Vec<String> = paragraph(&session)
            .into_iter()
            .map(|run| run.text)
            .collect();
        change(&mut session, letters(0.5));
        change(&mut session, to(JUSTIFIED));
        let renderer = pdf_render::PdfiumRenderer::new();
        let doc = renderer
            .open_document_from_bytes(session.save(), None)
            .unwrap();
        // Whole lines, so that every space in them counts.
        for text in texts.into_iter().filter(|text| text.contains(' ')) {
            let found = renderer.search(doc, text.clone(), pdf_render::Priority::Visible);
            assert_eq!(found.wait().unwrap().len(), 1, "{text:?}");
        }
    }
}

/// A line whose spaces are made close to an em wider.
const WIDE: &[u8] = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line of it here) Tj \
    T* (two words apart) Tj T* (so on) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";

/// A word a retype pushed along is the one that is spaced and no equal one,
/// and spacing pushes nothing itself.
#[test]
fn a_pushed_word_is_spaced_and_pushes_nothing() {
    let content = b"BT /F1 12 Tf 40 200 Td (fa) Tj 1 0 0 rg ( x) Tj 0 0 1 rg ( x) Tj ET";
    for checkpoint in [false, true] {
        let mut session = open(content);
        // As wide as one of the words it pushes.
        let retype = Command::ReplaceTextRunContent {
            item: run(&session, "fa"),
            after: "fa x".to_string(),
        };
        session.try_record(retype).unwrap();
        let picked = session.read().text_runs[2].clone();
        let command = changed(vec![picked], letters(2.0));
        if checkpoint {
            session.record_after_checkpoint(command);
        } else {
            session.try_record(command).unwrap();
        }
        let saved = Session::open(session.save());
        let runs = saved.read().text_runs;
        let told = offer(&saved).text.unwrap();
        let of = |fill: [f64; 3]| told.iter().position(|o| o.style.fill_rgb == fill).unwrap();
        assert!(near(told[of(BLUE)].letter_spacing, 2.0));
        assert!(near(told[of(RED)].letter_spacing, 0.0));
        assert!(near(right(&runs[of(RED)]), runs[of(BLUE)].bbox.x));
    }

    let mut session = open(HELLO);
    let next = run(&session, " world");
    let command = changed(vec![run(&session, "Hello")], letters(2.0));
    session.record_in_the_queue(command).unwrap();
    let command = style(vec![next.clone()], None, Some(RED));
    session.record_in_the_queue(command).expect("not pushed");
    agrees_tightly(&session);
    assert!(same(run(&session, " world").bbox, next.bbox));
}

/// A line longer than the page shows, since a word of it was retyped, fills
/// the width as it is saved.
#[test]
fn a_line_with_pushed_words_is_justified_as_it_will_be_saved() {
    let content = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line that is long) Tj \
        T* (a word) Tj ( x of) Tj ( x it) Tj T* (so on) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";
    for checkpoint in [false, true] {
        let mut session = open(content);
        let retype = Command::ReplaceTextRunContent {
            item: run(&session, "a word"),
            after: "a longer word".to_string(),
        };
        session.try_record(retype).unwrap();
        let command = changed(paragraph(&session), to(JUSTIFIED));
        if checkpoint {
            session.record_after_checkpoint(command);
        } else {
            session.try_record(command).expect("takes it");
        }
        let saved = Session::open(session.save());
        assert!(is_justified(&saved));
        let end = |text: &str| right(&run(&saved, text));
        assert!(tight(end(LONG), end(" x it")));
        assert!(tight(end("a longer word"), run(&saved, " x of").bbox.x));
        assert!(tight(end(" x of"), run(&saved, " x it").bbox.x));
        // And each of its words can still be edited alone.
        let command = style(vec![run(&session, " x it")], None, Some(RED));
        session.try_record(command).expect("takes a colour");
        let saved = Session::open(session.save());
        assert_eq!(look(&saved, " x it").1, Some(RED));
        assert_eq!(look(&saved, " x of").1, Some([0.0; 3]));
    }
}

/// Where the queue cannot be written in memory, and for a page that shares
/// what it paints.
#[test]
fn a_protected_file_and_a_shared_page_take_both() {
    let passwords = ("open-test", "owner-test");
    let mut session = open(PARAGRAPH).protected(passwords);
    for asked in [to(JUSTIFIED), letters(1.0), to(LEFT), to(JUSTIFIED)] {
        let command = changed(paragraph(&session), asked);
        session.record_in_the_queue(command).expect("takes it");
    }
    let saved = Session::unlocked(session.save(), passwords);
    assert!(is_justified(&saved) && is_justified(&session));
    for (saved, shown) in paragraph(&saved).iter().zip(paragraph(&session)) {
        assert!(tight(saved.bbox.width, shown.bbox.width));
    }

    let mut session = Session::open(file(&[PARAGRAPH, PARAGRAPH], true, dictionary! {}));
    let before = session.read_page(SECOND).text_runs;
    change(&mut session, letters(1.0));
    change(&mut session, to(JUSTIFIED));
    let saved = Session::open(session.save());
    for (now, before) in saved.read_page(SECOND).text_runs.iter().zip(&before) {
        assert!(same(now.bbox, before.bbox));
    }
    assert!(is_justified(&saved));
}

/// Where the ink of the row of `run` begins and ends, as pdfium draws it.
fn ink(session: &Session, run: &TextRun) -> Vec<(usize, usize)> {
    let (width, height, pixels) = raster(session.save(), 0);
    let row = |y: f64| (height as f64 - y) as usize;
    let rows = row(run.bbox.y + run.bbox.height)..row(run.bbox.y);
    let is_inked = |x: &usize| rows.clone().any(|y| pixels[(y * width + x) * 4 + 1] < 160);
    let mut stretches: Vec<(usize, usize)> = Vec::new();
    for x in (0..width).filter(is_inked) {
        match stretches.last_mut() {
            Some(last) if last.1 + 1 == x => last.1 = x,
            _ => stretches.push((x, x)),
        }
    }
    stretches
}

/// The letters themselves, on the page pdfium draws: each as far on as the
/// spacing says, and the last of a justified line at the edge.
#[test]
fn the_letters_are_painted_where_the_boxes_say() {
    let mut session = open(b"BT /F1 20 Tf 40 200 Td (HHH) Tj ET");
    let before = ink(&session, &run(&session, "HHH"));
    let command = changed(vec![run(&session, "HHH")], letters(15.0));
    session.try_record(command).unwrap();
    let after = ink(&session, &run(&session, "HHH"));
    assert_eq!((before.len(), after.len()), (3, 3));
    for (at, (before, after)) in before.iter().zip(&after).enumerate() {
        assert!((before.0 + 15 * at).abs_diff(after.0) <= 1, "{after:?}");
    }

    let mut session =
        open(b"BT /F1 20 Tf 24 TL 40 200 Td (HH HH HHHHH) Tj T* (HH H HHHH) Tj T* (HH) Tj ET");
    let lines = |session: &Session| -> Vec<Vec<(usize, usize)>> {
        (paragraph(session).iter())
            .map(|run| ink(session, run))
            .collect()
    };
    let before = lines(&session);
    change(&mut session, to(JUSTIFIED));
    let after = lines(&session);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    let end = |line: &[(usize, usize)]| line.last().unwrap().1;
    assert!(end(&before[1]) + 5 < end(&before[0]));
    assert!(end(&after[1]).abs_diff(end(&after[0])) <= 1, "{after:?}");
    assert_eq!(after[1][0], before[1][0]);
}

#[test]
fn what_is_refused_is_told_by_name_and_records_nothing() {
    let wide = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line that is long) Tj T* (a b) Tj \
        T* (so on) Tj ET";
    let one_word =
        b"BT /F1 10 Tf 14 TL 40 200 Td (a first line) Tj T* (second) Tj T* (so on) Tj ET";
    let invisible = b"BT /F1 10 Tf 3 Tr 40 200 Td (Hello) Tj ET";
    for (content, asked, why) in [
        (&wide[..], to(JUSTIFIED), TextStyleRefusal::GapsTooWide),
        (one_word, to(JUSTIFIED), TextStyleRefusal::NoSpaces),
        (HELLO, to(JUSTIFIED), TextStyleRefusal::NotOneParagraph),
        (
            HELLO,
            letters(12.5),
            TextStyleRefusal::LetterSpacingOutOfRange,
        ),
        (
            HELLO,
            letters(-2.5),
            TextStyleRefusal::LetterSpacingOutOfRange,
        ),
        (invisible, letters(1.0), TextStyleRefusal::Invisible),
    ] {
        let mut session = open(content);
        let (before, saved) = (session.document.clone(), session.save());
        let command = changed(paragraph(&session), asked);
        let error = session.record_in_the_queue(command).unwrap_err();
        assert_eq!(pdf_save::text_style_refusal(&error), Some(why), "{asked:?}");
        assert_eq!(session.document, before);
        assert_eq!(session.save(), saved);
    }
}
