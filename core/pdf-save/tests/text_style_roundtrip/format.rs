//! The format of one text given to another (#972) through the same pipeline:
//! bold, italic and underline together with size, colour and letter spacing.

use super::*;

pub(super) const PLAIN: TextRunLook = TextRunLook {
    bold: false,
    italic: false,
    underline: false,
    strike: false,
};
const ALL: TextRunLook = TextRunLook {
    bold: true,
    italic: true,
    underline: true,
    strike: false,
};
pub(super) const BOLD_AND_LINE: TextRunLook = TextRunLook {
    bold: true,
    underline: true,
    ..PLAIN
};
/// Three words of a line, the last two the same, and a line of its own.
const WORDS: &[u8] = b"BT /F1 12 Tf 40 200 Td (one) Tj ( two) Tj ( two) Tj ET \
    BT /F1 12 Tf 40 100 Td (far) Tj ET";

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Format {
    pub(super) look: Option<TextRunLook>,
    pub(super) size: Option<f64>,
    pub(super) fill: Option<[f64; 3]>,
    pub(super) letters: Option<f64>,
}

const WHOLE: Format = Format {
    look: Some(ALL),
    size: Some(20.0),
    fill: Some(RED),
    letters: Some(1.0),
};

pub(super) fn look_of(session: &Session, run: &TextRun) -> TextRunLook {
    let sources = ImportedSources::none();
    pdf_save::pending_text_run_look_of(&session.document, &session.base, sources, run)
        .expect("reads")
        .expect("is there")
        .look
}

/// `format` for `runs`, as a shell asks for it: a look for each run.
pub(super) fn formatted(session: &Session, runs: &[TextRun], format: Format) -> Command {
    let mut children = Vec::new();
    for run in format.look.iter().flat_map(|_| runs) {
        children.push(Command::RestyleTextRun {
            item: run.clone(),
            from: look_of(session, run),
            to: format.look.unwrap(),
        });
    }
    let mut text = style(runs.to_vec(), format.size, format.fill);
    if let Command::SetTextStyle { letter_spacing, .. } = &mut text {
        *letter_spacing = format.letters;
    }
    children.push(text);
    Command::Batch(children)
}

pub(super) fn give(session: &mut Session, runs: &[TextRun], format: Format) {
    let command = formatted(session, runs, format);
    session.try_format(command).expect("the text takes it");
}

pub(super) fn runs(session: &Session, texts: &[&str]) -> Vec<TextRun> {
    texts.iter().map(|text| run(session, text)).collect()
}

pub(super) fn tight(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
        .iter()
        .all(|apart| apart.abs() < 1e-6)
}

/// `texts` as they are shown are what is saved, to 1e-6, in the same look.
pub(super) fn is_saved_as_shown(session: &Session, texts: &[&str]) -> Session {
    let saved = Session::open(session.save());
    for text in texts {
        let (shown, written) = (run(session, text), run(&saved, text));
        assert!(tight(shown.bbox, written.bbox), "{shown:?} {written:?}");
        assert_eq!(look_of(session, &shown), look_of(&saved, &written));
        assert_eq!(look(session, text).1, look(&saved, text).1);
        assert!(near(look(session, text).0, look(&saved, text).0));
    }
    saved
}

/// The line under each of `texts` is as long as it, a twentieth of its size
/// thick and a tenth below its baseline.
pub(super) fn lines_fit(saved: &Session, texts: &[&str]) {
    let page = saved.read();
    assert_eq!(page.paths.len(), texts.len(), "{:?}", page.paths);
    for text in texts {
        let run = run(saved, text);
        let size = look(saved, text).0;
        let line = rect_under(&run, size, look_of(saved, &run));
        assert!(
            page.paths.iter().any(|path| same(path.bbox, line)),
            "{text}: {line:?} is not in {:?}",
            page.paths
        );
    }
}

/// Under a slanted run it is as long as the run is without its slant, a
/// quarter of which is below the baseline.
fn rect_under(run: &TextRun, size: f64, look: TextRunLook) -> Rect {
    let lean = if look.italic {
        size * 12f64.to_radians().tan()
    } else {
        0.0
    };
    Rect {
        x: run.bbox.x + lean / 4.0,
        y: baseline(run) - 0.15 * size,
        width: run.bbox.width - lean,
        height: 0.05 * size,
    }
}

#[test]
fn every_combination_of_parts_is_one_step_shown_saved_and_taken_back() {
    let texts = ["Hello", " world"];
    for mask in 1..64 {
        let on = |bit: u32| mask & (1 << bit) != 0;
        let to = TextRunLook {
            bold: on(0),
            italic: on(1),
            underline: on(2),
            strike: false,
        };
        let format = Format {
            look: Some(to),
            size: on(3).then_some(20.0),
            fill: on(4).then_some(RED),
            letters: on(5).then_some(1.0),
        };
        let mut session = open_with_bold(HELLO);
        let before = session.read();
        let words = runs(&session, &texts);
        give(&mut session, &words, format);
        assert_eq!(session.document.pending_edits.undo_depth(), 1);
        for text in texts {
            assert_eq!(look_of(&session, &run(&session, text)), to, "{format:?}");
            assert!(near(look(&session, text).0, format.size.unwrap_or(12.0)));
            let fill = format.fill.unwrap_or_default();
            assert_eq!(look(&session, text).1, Some(fill));
        }
        // A restyle alone is not measured, as it is not when it is toggled.
        if mask >= 8 {
            let saved = is_saved_as_shown(&session, &texts);
            lines_fit(&saved, if on(2) { &texts } else { &[] });
        }
        assert!(pdf_save::checkpoint::undo(&mut session));
        assert_eq!(session.read(), before);
        assert_eq!(look_of(&session, &words[0]), PLAIN);
        let shown = |session: &Session| {
            let runs = session.read().text_runs;
            runs.iter().map(|run| run.bbox).collect::<Vec<_>>()
        };
        assert!(pdf_save::checkpoint::redo(&mut session));
        let redone = shown(&session);
        assert_eq!(look_of(&session, &run(&session, "Hello")), to);
        assert_eq!(redone, shown(&session));
    }
}

/// Bold in a face of its own makes the first word longer, and the second,
/// with the line it already has, starts further on.
#[test]
fn the_lines_of_words_that_bold_pushes_go_along() {
    let texts = ["Hello", " world"];
    let line = TextRunLook {
        underline: true,
        ..PLAIN
    };
    for size in [None, Some(20.0)] {
        for lined in [&[][..], &[" world"], &["Hello", " world"]] {
            for written in [false, true] {
                let mut session = open_with_bold(HELLO);
                for text in lined {
                    let command = restyled(run(&session, text), line);
                    session.try_record(command).unwrap();
                }
                if written {
                    session = Session::open(session.save());
                }
                let words = runs(&session, &texts);
                let format = Format {
                    look: Some(BOLD_AND_LINE),
                    size,
                    ..Format::default()
                };
                give(&mut session, &words, format);
                let saved = is_saved_as_shown(&session, &texts);
                assert!(run(&saved, " world").bbox.x > words[1].bbox.x + 0.5);
                lines_fit(&saved, &texts);
                // Those the reader sees go where they are saved.
                let shown = session.read().paths;
                assert_eq!(shown.len(), if written { lined.len() } else { 0 });
                let saved = saved.read().paths;
                for line in shown {
                    assert!(saved.iter().any(|path| same(path.bbox, line.bbox)));
                }
            }
        }
    }
}

/// The line under a text is drawn in the colour the text is given.
#[test]
fn the_line_under_it_is_painted_in_its_new_colour() {
    let mut session = open_with_bold(b"BT /F1 20 Tf 40 200 Td (one) Tj ET");
    let word = runs(&session, &["one"]);
    give(&mut session, &word, WHOLE);
    let saved = is_saved_as_shown(&session, &["one"]);
    let line = saved.read().paths[0].bbox;
    let (width, height, pixels) = raster(session.save(), 0);
    let row = height - (line.y + line.height / 2.0) as usize - 1;
    let at = 4 * (row * width + (line.x + line.width / 2.0) as usize);
    assert!(pixels[at] > 200 && pixels[at + 1] < 120 && pixels[at + 2] < 120);
}

#[test]
fn a_paragraph_takes_it_as_the_one_text_it_is() {
    let lines = ["a first line of it", "a second line of", "it"];
    let mut session = open_with_bold(PARAGRAPH);
    let words = runs(&session, &lines);
    let format = Format {
        look: Some(BOLD_AND_LINE),
        size: Some(15.0),
        fill: Some(RED),
        letters: None,
    };
    give(&mut session, &words, format);
    assert_eq!(session.document.pending_edits.undo_depth(), 1);
    let saved = is_saved_as_shown(&session, &lines);
    lines_fit(&saved, &lines);
    for (index, line) in lines.iter().enumerate() {
        let run = run(&saved, line);
        assert!(near(run.bbox.x, 40.0));
        assert!(near(baseline(&run), 200.0 - 21.0 * index as f64));
    }
    let blocks = pdf_edit::group_text_paragraphs(&saved.read().text_runs);
    assert_eq!(blocks.len(), 2, "it is still one paragraph");
    assert!(same(
        run(&saved, "far").bbox,
        run(&open(PARAGRAPH), "far").bbox
    ));
}

/// A justified paragraph stays so, in its new widths.
#[test]
fn a_justified_paragraph_stays_justified() {
    let lines = ["a first line of it", "a second line of", "it"];
    let with_size = Format {
        look: Some(BOLD_AND_LINE),
        size: Some(14.0),
        ..Format::default()
    };
    let with_colour = Format {
        size: None,
        fill: Some(RED),
        ..with_size
    };
    for format in [with_size, with_colour] {
        let mut session = open_with_bold(PARAGRAPH);
        let mut justify = style(runs(&session, &lines), None, None);
        if let Command::SetTextStyle { arrange, .. } = &mut justify {
            *arrange = Some(pdf_document::Arrange {
                align: Some(pdf_document::LineAlign::Justified),
                leading: None,
            });
        }
        session.try_record(justify).unwrap();
        let edge = |session: &Session, line: &str| {
            let run = run(session, line);
            run.bbox.x + run.bbox.width
        };
        assert!(near(edge(&session, lines[0]), edge(&session, lines[1])));
        let words = runs(&session, &lines);
        give(&mut session, &words, format);
        let saved = is_saved_as_shown(&session, &lines);
        assert!(near(edge(&saved, lines[0]), edge(&saved, lines[1])));
        lines_fit(&saved, &lines);
    }
}

/// Two equal words, the second pushed onto nothing or by a retype: the one
/// that was asked for takes it, whichever way it is told.
#[test]
fn one_of_two_equal_words_takes_it_alone() {
    for nth in [1, 2] {
        for retype in [false, true] {
            for checkpoint in [false, true] {
                let mut session = open_with_bold(WORDS);
                if retype {
                    retyped(&mut session, "one", "one and");
                }
                if checkpoint {
                    session = Session::open(session.save());
                }
                let word = session.read().text_runs[nth].clone();
                assert_eq!(word.text, " two");
                give(&mut session, &[word], WHOLE);
                let saved = Session::open(session.save());
                let (shown, written) = (session.read().text_runs, saved.read().text_runs);
                let sizes: Vec<f64> = looks(&saved, &written).iter().map(|look| look.0).collect();
                let mut expected = vec![12.0; 4];
                expected[nth] = 20.0;
                assert_eq!(sizes, expected, "{nth} {retype} {checkpoint}");
                assert!(tight(shown[nth].bbox, written[nth].bbox));
                assert_eq!(look_of(&saved, &written[nth]), ALL);
                assert_eq!(look_of(&saved, &written[3 - nth]), PLAIN);
            }
        }
    }
}

/// Every word of a line with two equal ones, in whatever order it is painted
/// and pushed: each run saved is the one shown, and has all of the format.
#[test]
fn equal_words_that_push_one_another_take_it_together() {
    let last_first: &[u8] = b"BT /F1 12 Tf 62.008 200 Td ( two) Tj ET \
        BT /F1 12 Tf 40 200 Td (one) Tj ( two) Tj ET BT /F1 12 Tf 40 100 Td (far) Tj ET";
    for content in [WORDS, last_first] {
        let bold = Format {
            look: Some(BOLD),
            ..WHOLE
        };
        let no_size = Format {
            size: None,
            ..WHOLE
        };
        let pairs = [[WHOLE, no_size], [bold, WHOLE]];
        for (retype, formats) in pairs.iter().flat_map(|pair| [(false, pair), (true, pair)]) {
            let mut session = open_with_bold(content);
            if retype {
                retyped(&mut session, "one", "one and");
            }
            for format in *formats {
                let words = session.read().text_runs;
                give(&mut session, &words, format);
                let saved = Session::open(session.save());
                let (shown, written) = (session.read().text_runs, saved.read().text_runs);
                assert_eq!(shown.len(), written.len());
                for (shown, written) in shown.iter().zip(&written) {
                    assert_eq!(shown.text, written.text);
                    assert!(tight(shown.bbox, written.bbox), "{shown:?} {written:?}");
                    assert_eq!(Some(look_of(&saved, written)), format.look);
                    assert!(near(
                        looks(&saved, std::slice::from_ref(written))[0].0,
                        20.0
                    ));
                }
            }
        }
    }
}

/// What is typed after it is as wide as the format makes it, and drawn so.
#[test]
fn text_typed_after_it_has_its_spacing_and_size() {
    for look in [
        TextRunLook {
            underline: true,
            ..PLAIN
        },
        BOLD,
    ] {
        let mut session = open(HELLO);
        let words = runs(&session, &["Hello"]);
        let format = Format {
            look: Some(look),
            ..WHOLE
        };
        give(&mut session, &words, format);
        let sources = ImportedSources::none();
        let hello = run(&session, "Hello");
        let drawn = pdf_save::text_run_style_of(&session.document, &session.base, sources, &hello)
            .unwrap()
            .unwrap();
        assert!(near(drawn.font_size, 20.0));
        retyped(&mut session, "Hello", "Hello you");
        assert_eq!(session.document.pending_edits.undo_depth(), 2);
        is_saved_as_shown(&session, &["Hello you"]);
    }
}

/// Given one format after another, and each taken back and given again.
#[test]
fn formats_follow_one_another() {
    let texts = ["one", "far"];
    let small = Format {
        look: Some(TextRunLook {
            underline: true,
            ..PLAIN
        }),
        size: Some(9.0),
        fill: Some(BLUE),
        letters: Some(0.0),
    };
    let steps = [
        WHOLE,
        small,
        WHOLE,
        Format {
            look: Some(PLAIN),
            ..small
        },
    ];
    let mut session = open_with_bold(WORDS);
    let mut states = vec![session.read().text_runs];
    for format in steps {
        let words = runs(&session, &texts);
        give(&mut session, &words, format);
        let saved = is_saved_as_shown(&session, &texts);
        let look = format.look.unwrap();
        lines_fit(&saved, if look.underline { &texts } else { &[] });
        for text in texts {
            assert_eq!(look_of(&saved, &run(&saved, text)), look);
        }
        assert_eq!(saved_sizes(&session, "one"), [format.size.unwrap()]);
        states.push(session.read().text_runs);
    }
    // A checkpoint shows the words it pushed where they are.
    let boxes = |runs: &[TextRun]| {
        let formatted = runs.iter().filter(|run| texts.contains(&run.text.as_str()));
        formatted.map(|run| run.bbox).collect::<Vec<_>>()
    };
    for state in states.iter().rev().skip(1) {
        assert!(pdf_save::checkpoint::undo(&mut session));
        assert_eq!(boxes(&session.read().text_runs), boxes(state));
    }
    assert!(!pdf_save::checkpoint::undo(&mut session));
    for state in &states[1..] {
        assert!(pdf_save::checkpoint::redo(&mut session));
        assert_eq!(boxes(&session.read().text_runs), boxes(state));
        is_saved_as_shown(&session, &texts);
    }
}

/// Each other edit of the text after it, on its own and then with a size,
/// which finds it wherever that edit left it.
#[test]
fn every_other_edit_goes_after_it() {
    for bold_face in [false, true] {
        for (name, edit) in EDITS.into_iter().filter(|(name, _)| *name != "delete") {
            let mut session = if bold_face {
                open_with_bold(HELLO)
            } else {
                open(HELLO)
            };
            let words = runs(&session, &["Hello"]);
            give(&mut session, &words, WHOLE);
            let command = edit(&session, run(&session, "Hello"));
            session
                .try_record(command)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let text = word(&session).unwrap().text;
            assert!(near(look(&session, &text).0, 20.0), "{name}");
            let command = style(vec![word(&session).unwrap()], Some(9.0), None);
            session.try_record(command).unwrap();
            is_saved_as_shown(&session, &[&text]);
            assert_eq!(saved_sizes(&session, &text), [9.0], "{name}");
        }
    }
}

/// Bold off again, alone and as part of another format.
#[test]
fn bold_comes_off_after_it() {
    for bold_face in [false, true] {
        let mut session = if bold_face {
            open_with_bold(HELLO)
        } else {
            open(HELLO)
        };
        let words = runs(&session, &["Hello"]);
        give(&mut session, &words, WHOLE);
        let hello = run(&session, "Hello");
        let off = Command::RestyleTextRun {
            item: hello,
            from: ALL,
            to: PLAIN,
        };
        session.try_record(off).unwrap();
        let saved = Session::open(session.save());
        assert_eq!(look_of(&saved, &run(&saved, "Hello")), PLAIN);
        assert!(saved.read().paths.is_empty());
        assert_eq!(saved_sizes(&session, "Hello"), [20.0]);
    }
}

/// Where the queue is never written in memory: taken, saved under the same
/// passwords, and an edit that would not find it is refused, not lost.
#[test]
fn a_protected_file_takes_it_in_the_queue() {
    let passwords = ("open-test", "owner-test");
    for bold_face in [false, true] {
        let plain = if bold_face {
            open_with_bold(HELLO)
        } else {
            open(HELLO)
        };
        let mut session = plain.protected(passwords);
        let texts = ["Hello", " world"];
        let words = runs(&session, &texts);
        let command = formatted(&session, &words, WHOLE);
        let sources = ImportedSources::none();
        pdf_save::record_text_format(&mut session.document, &session.base, sources, command)
            .expect("takes it");
        let saved = Session::unlocked(session.save(), passwords);
        for text in texts {
            let (shown, written) = (run(&session, text), run(&saved, text));
            assert!(tight(shown.bbox, written.bbox));
            assert_eq!(look_of(&saved, &written), ALL);
        }
        let queue = session.document.pending_edits.clone();
        let words = runs(&session, &texts);
        let format = Format {
            look: Some(PLAIN),
            size: Some(9.0),
            ..Format::default()
        };
        let command = formatted(&session, &words, format);
        let again =
            pdf_save::record_text_format(&mut session.document, &session.base, sources, command);
        if bold_face {
            // It goes by another font once written.
            assert!(matches!(again, Err(pdf_save::RecordError::SaveFirst)));
            assert_eq!(session.document.pending_edits, queue);
        } else {
            again.expect("takes it again");
            assert_eq!(session.document.pending_edits.undo_depth(), 2);
        }
        let saved = Session::unlocked(session.save(), passwords);
        for text in texts {
            assert!(tight(run(&session, text).bbox, run(&saved, text).bbox));
        }
    }
}

#[test]
fn text_on_a_page_that_is_not_in_the_file_yet_takes_the_format() {
    let mut session = open_with_bold(HELLO);
    let word = Selection {
        runs: vec![run(&session, "Hello")],
        ..Selection::default()
    };
    let size = pdf_document::PageSize::A4;
    let portrait = pdf_document::Orientation::Portrait;
    let insert = Command::insert_blank_page(&mut session.document, 1, size, portrait).unwrap();
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, insert));
    session.document.pending_edits = log;
    let page = session.document.pages[1].id;
    session.paste(page, &word, 50.0, 50.0);
    let copy = run_on(&session, page, "Hello");
    let corner = (copy.bbox.x, baseline(&copy));
    let format = Format {
        look: Some(BOLD_AND_LINE),
        ..WHOLE
    };
    give(&mut session, &[copy], format);
    let copy = run_on(&session, page, "Hello");
    assert!(near(copy.bbox.x, corner.0) && near(baseline(&copy), corner.1));
    let saved = Session::open(session.save());
    let written = run_on(&saved, SECOND, "Hello");
    assert!(tight(written.bbox, copy.bbox));
    assert_eq!(look_of(&saved, &written), BOLD_AND_LINE);
    assert!(near(looks(&saved, &[written])[0].0, 20.0));
}

/// Nothing of it is kept when a part cannot be, whichever part it is.
#[test]
fn what_one_part_cannot_take_leaves_everything_as_it_was() {
    let too_large = Format {
        size: Some(5000.0),
        ..WHOLE
    };
    let bold_off = Format {
        look: Some(PLAIN),
        ..WHOLE
    };
    for (content, format, why) in [
        (
            &b"BT 3 Tr /F1 12 Tf 40 200 Td (Hello) Tj ET"[..],
            Format {
                look: Some(TextRunLook {
                    underline: true,
                    ..PLAIN
                }),
                ..WHOLE
            },
            Some(TextStyleRefusal::Invisible),
        ),
        (HELLO, too_large, Some(TextStyleRefusal::SizeOutOfRange)),
        (b"BT /F2 12 Tf 40 200 Td (Hello) Tj ET", bold_off, None),
    ] {
        for queued in [false, true] {
            let mut session = if format.look == Some(PLAIN) {
                open_with_only_bold(content)
            } else {
                open_with_bold(content)
            };
            if queued {
                let item = run(&session, "Hello");
                let to = Rect {
                    x: 60.0,
                    ..item.bbox
                };
                session.record(Command::MoveTextRun { item, to });
            }
            let (document, bytes) = (session.document.clone(), session.save());
            let words = runs(&session, &["Hello"]);
            let command = formatted(&session, &words, format);
            let sources = ImportedSources::none();
            let error = pdf_save::record_text_format(
                &mut session.document,
                &session.base,
                sources,
                command.clone(),
            )
            .unwrap_err();
            assert_eq!(pdf_save::text_style_refusal(&error), why);
            let error = session.try_format(command);
            assert!(
                error.is_err(),
                "{content:?} {queued} {:?}",
                session.document.pending_edits
            );
            assert_eq!(session.document, document);
            // With an edit in the queue no two saves are the same bytes.
            if !queued {
                assert_eq!(session.save(), bytes);
            }
            let page = |bytes: Vec<u8>| Session::open(bytes).read();
            assert_eq!(page(session.save()), page(bytes));
        }
    }
}

/// [`open`], with no font but a bold one, `/F2`.
fn open_with_only_bold(content: &[u8]) -> Session {
    let bytes = file(&[content], false, dictionary! {});
    let mut doc = lopdf::Document::load_mem(&bytes).unwrap();
    for object in doc.objects.values_mut() {
        if let Ok(Object::Dictionary(fonts)) =
            (object.as_dict_mut()).and_then(|dict| dict.get_mut(b"Font"))
        {
            *fonts = dictionary! { "F2" => dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
                "Encoding" => "WinAnsiEncoding",
            } };
        }
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

/// A part that changes nothing is left out, and with one part left it is the
/// very step that part is on its own.
#[test]
fn a_part_that_changes_nothing_is_left_out() {
    let mut session = open(HELLO);
    let words = runs(&session, &["Hello"]);
    let nothing = Format {
        look: Some(PLAIN),
        ..Format::default()
    };
    give(&mut session, &words, nothing);
    assert!(session.document.pending_edits.entries().is_empty());

    let size = Format {
        size: Some(20.0),
        ..nothing
    };
    give(&mut session, &words, size);
    let mut alone = open(HELLO);
    set(&mut alone, &["Hello"], Some(20.0), None);
    let entries = |session: &Session| session.document.pending_edits.entries().to_vec();
    assert_eq!(entries(&session), entries(&alone));

    let bold = Format {
        look: Some(BOLD),
        ..Format::default()
    };
    let mut session = open(HELLO);
    give(&mut session, &words, bold);
    assert_eq!(entries(&session), [restyled(words[0].clone(), BOLD)]);
}
