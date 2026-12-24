//! What comes after a format (#972): the text typed over it, the shapes it
//! lies under, and what of it a lock is asked about.

use super::format::{
    formatted, give, is_saved_as_shown, lines_fit, look_of, runs, tight, Format, BOLD_AND_LINE,
    PLAIN,
};
use super::*;

const WORDS: [&str; 2] = ["Hello", " world"];
const LINE: TextRunLook = TextRunLook {
    underline: true,
    ..PLAIN
};
const ITALIC: TextRunLook = TextRunLook {
    italic: true,
    ..PLAIN
};

type Open = fn(&[u8]) -> Session;

fn spaced(runs: &[TextRun], letters: f64) -> Command {
    let mut command = style(runs.to_vec(), None, None);
    if let Command::SetTextStyle { letter_spacing, .. } = &mut command {
        *letter_spacing = Some(letters);
    }
    command
}

/// `runs` typed over with `text`, as a shell's editor does it.
fn typed_over(session: &mut Session, runs: &[TextRun], text: &str) {
    let none = ImportedSources::none();
    let (document, base) = (&session.document, &session.base);
    let retype = pdf_save::retype_text_block_of(document, base, none, runs, text, false);
    let retype = retype.expect("measures").expect("a batch");
    session.try_record(retype).expect("retypes");
}

/// Bold in a face of its own changes the font of the run: with a size, in one
/// step or in two, the editor still opens in its size and colour, and what is
/// typed is as wide as it is saved.
#[test]
fn text_in_a_bold_face_is_opened_and_typed_over_in_its_format() {
    for order in ["one step", "size first", "bold first"] {
        let mut session = open_with_bold(HELLO);
        let words = runs(&session, &["Hello"]);
        let sized = style(words.clone(), Some(20.0), Some(RED));
        let bold = restyled(words[0].clone(), BOLD);
        match order {
            "one step" => {
                let format = Format {
                    look: Some(BOLD),
                    size: Some(20.0),
                    fill: Some(RED),
                    letters: None,
                };
                give(&mut session, &words, format);
            }
            "size first" => {
                session.try_record(sized).unwrap();
                let bold = restyled(run(&session, "Hello"), BOLD);
                session.try_record(bold).unwrap();
            }
            _ => {
                session.try_record(bold).unwrap();
                let sized = style(runs(&session, &["Hello"]), Some(20.0), Some(RED));
                session.try_record(sized).unwrap();
            }
        }
        let hello = run(&session, "Hello");
        let none = ImportedSources::none();
        let drawn = pdf_save::text_run_style_of(&session.document, &session.base, none, &hello);
        let drawn = drawn.expect(order).expect("is there");
        assert!(near(drawn.font_size, 20.0), "{order}");
        assert_eq!(drawn.fill_rgb, RED, "{order}");
        typed_over(&mut session, &[hello], "Hello you");
        let saved = is_saved_as_shown(&session, &["Hello you"]);
        assert_eq!(look_of(&saved, &run(&saved, "Hello you")), BOLD, "{order}");
    }
}

/// It wraps where the bold and spaced letters do, not the regular ones.
#[test]
fn a_bold_and_spaced_paragraph_wraps_as_it_is_saved() {
    let lines = ["a first line of it", "a second line of", "it"];
    let text = "a first line of it that goes on for quite a while longer than it did";
    for in_one in [true, false] {
        let mut session = open_with_bold(PARAGRAPH);
        let words = runs(&session, &lines);
        if in_one {
            let format = Format {
                look: Some(BOLD),
                letters: Some(1.0),
                ..Format::default()
            };
            give(&mut session, &words, format);
        } else {
            session.try_record(spaced(&words, 1.0)).unwrap();
            let words = runs(&session, &lines).into_iter();
            let bold = words.map(|run| restyled(run, BOLD)).collect();
            session.try_record(Command::Batch(bold)).unwrap();
        }
        let words = runs(&session, &lines);
        typed_over(&mut session, &words, text);
        let body = |session: &Session| {
            let mut runs = session.read().text_runs;
            runs.retain(|run| run.text != "far");
            runs
        };
        let saved = Session::open(session.save());
        let (shown, written) = (body(&session), body(&saved));
        assert_eq!(shown.len(), written.len());
        assert!(written.len() > 3, "{written:?}");
        for (shown, written) in shown.iter().zip(&written) {
            assert_eq!(shown.text, written.text);
            assert!(tight(shown.bbox, written.bbox), "{shown:?} {written:?}");
            assert_eq!(look_of(&saved, written), BOLD);
        }
    }
}

/// A slanted text leans past its last letter, typed over or not.
#[test]
fn a_slanted_text_typed_over_is_shown_as_long_as_it_is_saved() {
    for in_one in [true, false] {
        for checkpoint in [true, false] {
            for after in ["Hello you", "Hel"] {
                let mut session = open(HELLO);
                let words = runs(&session, &["Hello"]);
                let format = Format {
                    look: Some(ITALIC),
                    size: Some(20.0),
                    fill: None,
                    letters: Some(1.0),
                };
                if in_one {
                    give(&mut session, &words, format);
                } else {
                    session
                        .try_record(restyled(words[0].clone(), ITALIC))
                        .unwrap();
                    let words = runs(&session, &["Hello"]);
                    let plain = Format {
                        look: None,
                        ..format
                    };
                    give(&mut session, &words, plain);
                }
                let retype = Command::ReplaceTextRunContent {
                    item: run(&session, "Hello"),
                    after: after.to_string(),
                };
                if checkpoint {
                    session.try_record(retype).unwrap();
                } else {
                    session.record_in_the_queue(retype).unwrap();
                }
                is_saved_as_shown(&session, &[after]);
            }
        }
    }
}

/// The same once the file has the slant and the spaces, and in the font put in
/// for letters its own does not have.
#[test]
fn a_slanted_text_in_the_file_is_typed_over_as_long_as_it_is_saved() {
    let ways = [(false, false), (true, false), (true, true)];
    let all = ways.map(|way| [(way, None), (way, Some(1.0))]).concat();
    for ((reopen, inserted), letters) in all {
        // Only a composite font has another put in for it.
        let (content, text) = if inserted {
            (&b"BT /F0 12 Tf 40 200 Td <0001> Tj ET"[..], "A")
        } else {
            (HELLO, "Hello")
        };
        let mut session = open(content);
        let words = vec![session.read().text_runs[0].clone()];
        let format = Format {
            look: Some(ITALIC),
            size: Some(20.0),
            fill: None,
            letters,
        };
        give(&mut session, &words, format);
        if reopen {
            session = Session::open(session.save());
        }
        let (item, after) = (run(&session, text), "Hello you".to_string());
        let retype = if inserted {
            Command::ReplaceTextRunWithInsertedFont { item, after }
        } else {
            Command::ReplaceTextRunContent { item, after }
        };
        session.try_record(retype).unwrap();
        let shown = run(&session, "Hello you");
        let written = run(&Session::open(session.save()), "Hello you");
        assert!(
            tight(shown.bbox, written.bbox),
            "{reopen} {inserted} {letters:?}: {shown:?} {written:?}"
        );
    }
}

/// `session` saved with `shape` painted on top of everything.
fn with_on_top(session: &Session, shape: &str) -> Session {
    let mut doc = lopdf::Document::load_mem(&session.save()).unwrap();
    let page = doc.get_pages()[&1];
    doc.add_page_contents(page, shape.as_bytes().to_vec())
        .unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

/// Both words underlined, by `open`.
fn underlined(open: Open) -> Session {
    let mut session = open(HELLO);
    for text in WORDS {
        let command = restyled(run(&session, text), LINE);
        session.try_record(command).unwrap();
    }
    session
}

/// Only a line that has to go along with its pushed word is drawn anew, on
/// top. The others keep their place under what is painted over them.
#[test]
fn a_line_under_a_shape_stays_under_it_unless_it_is_pushed() {
    let openers: [(Open, usize); 2] = [(open, 0), (open_with_bold, 1)];
    for (open, pushed) in openers {
        for size in [None, Some(13.0)] {
            let mut session = with_on_top(&underlined(open), "q 0 1 0 rg 30 190 200 30 re f Q");
            let words = runs(&session, &WORDS);
            let format = Format {
                look: Some(BOLD_AND_LINE),
                size,
                ..Format::default()
            };
            give(&mut session, &words, format);
            let paths = Session::open(session.save()).read().paths;
            assert_eq!(paths.len(), 3);
            let cover = paths.iter().position(|path| near(path.bbox.width, 200.0));
            assert_eq!(cover, Some(2 - pushed), "{size:?} {paths:?}");
        }
    }
}

/// Other software writes a page out as one stream, the lines with the text.
#[test]
fn lines_in_the_stream_of_their_text_go_along_too() {
    let line = |x: f64, width: f64| {
        format!(
            " /VUnderline BMC q 1 0 0 1 0 0 cm 1 0 0 1 {x} 200 cm 0 0 0 rg \
             0 -1.8 {width} 0.6 re f Q EMC"
        )
    };
    let content = [
        String::from_utf8(HELLO.to_vec()).unwrap(),
        line(40.0, 27.336),
        line(67.336, 32.004),
    ]
    .concat();
    // The second time the page has a stream of its own already.
    for edited in [false, true] {
        for size in [None, Some(20.0)] {
            let mut session = open_with_bold(content.as_bytes());
            if edited {
                set(&mut session, &["Hello"], None, Some(BLUE));
            }
            let words = runs(&session, &WORDS);
            assert_eq!(look_of(&session, &words[1]), LINE);
            let format = Format {
                look: Some(BOLD_AND_LINE),
                size,
                ..Format::default()
            };
            give(&mut session, &words, format);
            let saved = is_saved_as_shown(&session, &WORDS);
            lines_fit(&saved, &WORDS);
            for text in WORDS {
                assert_eq!(look_of(&saved, &run(&saved, text)), BOLD_AND_LINE);
            }
        }
    }
}

/// A line drawn anew is painted after a shape it was under, while the page
/// shows it where it was: the two are no longer told by their order.
#[test]
fn a_shape_where_a_pushed_line_lands_is_not_taken_for_it() {
    let format = Format {
        look: Some(BOLD_AND_LINE),
        ..Format::default()
    };
    let mut session = underlined(open_with_bold);
    session = Session::open(session.save());
    let words = runs(&session, &WORDS);
    let mut tried = Session::open(session.save());
    give(&mut tried, &words, format);
    let tried = Session::open(tried.save());
    lines_fit(&tried, &WORDS);
    let paths = tried.read().paths;
    let line = paths.iter().max_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let at = line.unwrap().bbox;

    let shape = format!(
        "q 1 0 0 rg {} {} {} {} re f Q",
        at.x, at.y, at.width, at.height
    );
    let mut session = with_on_top(&session, &shape);
    let red = session.read().paths[2].clone();
    assert!(near(red.bbox.x, at.x));
    give(&mut session, &words, format);
    let queue = session.document.pending_edits.clone();
    assert!(session.try_record(Command::RemovePath(red)).is_err());
    assert_eq!(session.document.pending_edits, queue);
}

/// A format that only makes words bold leaves their lines alone, as the Bold
/// button does. Once one word pushes the line of another it draws those of all
/// the words again, each as long as its word is now, and has to name them all.
#[test]
fn a_bold_format_names_every_line_when_it_pushes_one_and_else_none() {
    let openers: [(Open, bool); 2] = [(open, false), (open_with_bold, true)];
    for (open, pushes) in openers {
        let session = Session::open(underlined(open).save());
        let lines = |texts: &[&str], size: Option<f64>| {
            let format = Format {
                look: Some(BOLD_AND_LINE),
                size,
                ..Format::default()
            };
            let command = formatted(&session, &runs(&session, texts), format);
            let sources = ImportedSources::none();
            let mut lines: Vec<f64> =
                pdf_save::lines_redrawn_by(&session.document, &session.base, sources, &command)
                    .iter()
                    .map(|line| line.bbox.x)
                    .collect();
            lines.sort_by(f64::total_cmp);
            lines
        };
        let at = |text: &str| run(&session, text).bbox.x;
        assert_eq!(lines(&["Hello"], None), []);
        let all = [at("Hello"), at(" world")];
        let named = if pushes { &all[..] } else { &[] };
        assert_eq!(lines(&WORDS, None), named);
        assert_eq!(lines(&WORDS, Some(20.0)), all);

        // What is not named is not drawn again.
        let mut bold = Session::open(session.save());
        let format = Format {
            look: Some(BOLD_AND_LINE),
            ..Format::default()
        };
        let words = runs(&bold, &WORDS);
        give(&mut bold, &words, format);
        let boxes = |bytes: Vec<u8>| -> Vec<Rect> {
            let paths = Session::open(bytes).read().paths;
            paths.iter().map(|path| path.bbox).collect()
        };
        let (before, after) = (boxes(session.save()), boxes(bold.save()));
        assert_eq!(before.iter().any(|line| !after.contains(line)), pushes);
        assert_eq!(before.iter().all(|line| !after.contains(line)), pushes);
    }
}
