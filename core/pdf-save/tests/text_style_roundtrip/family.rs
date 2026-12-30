//! Another font family for text of the file, through the same pipeline.

use pdf_document::{Arrange, FontFamily, LineAlign};

use super::format::{formatted, look_of, Format, PLAIN};
use super::*;

const BOLD: TextRunLook = TextRunLook {
    bold: true,
    ..PLAIN
};

fn in_family(runs: Vec<TextRun>, asked: FontFamily) -> Command {
    let mut command = style(runs, None, None);
    if let Command::SetTextStyle { family, .. } = &mut command {
        *family = Some(asked);
    }
    command
}

fn give(session: &mut Session, texts: &[&str], family: FontFamily) {
    let runs = texts.iter().map(|text| run(session, text)).collect();
    let recorded = session.try_record(in_family(runs, family));
    recorded.expect("the text takes it");
    agrees(session);
}

/// The font `text` is in, as the reader is told and as it is saved.
fn font_of(session: &Session, text: &str) -> String {
    let of = |session: &Session| {
        let sources = ImportedSources::none();
        let run = run(session, text);
        let style = pdf_save::text_run_style_of(&session.document, &session.base, sources, &run);
        style.unwrap().unwrap().base_font
    };
    let shown = of(session);
    assert_eq!(of(&Session::open(session.save())), shown);
    shown
}

#[test]
fn a_family_is_shown_saved_and_taken_back() {
    let contents: [(&[u8], &str, &str); 4] = [
        (HELLO, "Hello", " world"),
        (
            b"BT /F1 12 Tf 40 200 Td [(Hel) -20 (lo)] TJ ( world) Tj ET",
            "Hello",
            " world",
        ),
        (
            b"BT /F3 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET",
            "Hello",
            " world",
        ),
        (
            b"BT /F0 12 Tf 3 Tw 40 200 Td <000100030002> Tj <0001> Tj ET",
            "A B",
            "A",
        ),
    ];
    for (content, text, next) in contents {
        let mut session = open(content);
        let (had, before, after) = (
            font_of(&session, text),
            run(&session, text),
            run(&session, next),
        );
        for (family, face) in [
            (FontFamily::Courier, "Courier"),
            (FontFamily::TimesRoman, "Times-Roman"),
        ] {
            give(&mut session, &[text], family);
            assert_eq!(font_of(&session, text), face);
            assert!(same(run(&session, next).bbox, after.bbox));
            session.undo();
            agrees(&session);
            assert_eq!(font_of(&session, text), had);
            assert!(same(run(&session, text).bbox, before.bbox));
            session.redo();
            agrees(&session);
            assert_eq!(font_of(&session, text), face);
            session.undo();
        }
    }
}

/// The run goes by another font name once the first change is written.
#[test]
fn every_edit_can_follow_a_family() {
    let given = |content: &[u8]| {
        let mut session = open(content);
        give(&mut session, &["Hello"], FontFamily::Courier);
        session
    };
    for content in [HELLO, b"BT /F3 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET"] {
        let mut session = given(content);
        give(&mut session, &["Hello"], FontFamily::TimesRoman);
        assert_eq!(font_of(&session, "Hello"), "Times-Roman");
        set(&mut session, &["Hello"], Some(20.0), Some(RED));
        assert_eq!(font_of(&session, "Hello"), "Times-Roman");

        let mut session = given(content);
        let bold = restyled(run(&session, "Hello"), BOLD);
        session.try_record(bold).unwrap();
        agrees(&session);
        assert_eq!(look_of(&session, &run(&session, "Hello")), BOLD);
        give(&mut session, &["Hello"], FontFamily::TimesRoman);
        let saved = Session::open(session.save());
        assert_eq!(look_of(&saved, &run(&saved, "Hello")), BOLD);
        assert_eq!(font_of(&session, "Hello"), "Times-Roman");

        let mut session = given(content);
        let item = run(&session, "Hello");
        let after = "Hola ñ".to_string();
        let retyped = Command::ReplaceTextRunContent { item, after };
        session.try_record(retyped).unwrap();
        assert_eq!(font_of(&session, "Hola ñ"), "Courier");
    }
}

/// A look given in the same step is there first, so its face is the one the
/// family is given in.
#[test]
fn bold_and_a_family_are_one_step() {
    let mut session = open(HELLO);
    let runs = [run(&session, "Hello"), run(&session, " world")];
    let look = Some(TextRunLook {
        underline: true,
        ..BOLD
    });
    let format = Format {
        look,
        ..Format::default()
    };
    let mut command = formatted(&session, &runs, format);
    if let Command::Batch(children) = &mut command {
        if let Some(Command::SetTextStyle { family, .. }) = children.last_mut() {
            *family = Some(FontFamily::Courier);
        }
    }
    session.try_format(command).unwrap();
    assert_eq!(session.document.pending_edits.undo_depth(), 1);
    agrees(&session);
    let saved = Session::open(session.save());
    super::format::lines_fit(&saved, &["Hello", " world"]);
    assert_eq!(font_of(&session, " world"), "Courier");
    assert!(near(run(&saved, " world").bbox.x, 40.0 + 5.0 * 7.2));
}

/// What a bold face can be taken off for goes by the font it has now: the
/// file has a regular Helvetica, and no regular Times.
#[test]
fn the_look_is_that_of_the_family_it_has_now() {
    let mut fonts = fonts();
    fonts.set(
        "F2",
        dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
            "Encoding" => "WinAnsiEncoding",
        },
    );
    let content = b"BT /F2 12 Tf 40 200 Td (Hello) Tj /F1 12 Tf ( world) Tj ET";
    let mut document = lopdf::Document::load_mem(&file(&[content], false, dictionary! {})).unwrap();
    let page = document.get_pages()[&1];
    let page = document.get_dictionary_mut(page).unwrap();
    page.set("Resources", dictionary! { "Font" => fonts });
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    let mut session = Session::open(bytes);
    let look = |session: &Session, text: &str| {
        let sources = ImportedSources::none();
        let item = run(session, text);
        pdf_save::pending_text_run_look_of(&session.document, &session.base, sources, &item)
            .unwrap()
            .unwrap()
    };
    assert!(look(&session, "Hello").can_remove_bold);
    give(&mut session, &["Hello"], FontFamily::TimesRoman);
    assert_eq!(font_of(&session, "Hello"), "Times-Bold");
    // Made bold by the same step, by the face the file has.
    let format = Format {
        look: Some(BOLD),
        ..Format::default()
    };
    let mut command = formatted(&session, &[run(&session, " world")], format);
    if let Command::Batch(children) = &mut command {
        if let Some(Command::SetTextStyle { family, .. }) = children.last_mut() {
            *family = Some(FontFamily::TimesRoman);
        }
    }
    session.try_format(command).unwrap();
    let saved = Session::open(session.save());
    for text in ["Hello", " world"] {
        let queued = look(&session, text);
        assert_eq!(queued.look, BOLD);
        assert!(!queued.can_remove_bold);
        assert_eq!(queued, look(&saved, text));
    }
}

#[test]
fn a_justified_paragraph_stays_so() {
    let mut session = open(PARAGRAPH);
    let lines = ["a first line of it", "a second line of", "it"];
    let mut justify = style(
        lines.iter().map(|line| run(&session, line)).collect(),
        None,
        None,
    );
    if let Command::SetTextStyle { arrange, .. } = &mut justify {
        *arrange = Some(Arrange {
            align: Some(LineAlign::Justified),
            leading: None,
        });
    }
    session.try_record(justify).unwrap();
    give(&mut session, &lines, FontFamily::TimesRoman);
    let saved = Session::open(session.save());
    let (first, second) = (run(&saved, lines[0]).bbox, run(&saved, lines[1]).bbox);
    assert!(near(first.width, second.width));
    assert_eq!(font_of(&session, lines[1]), "Times-Roman");
}

#[test]
fn letters_no_standard_font_has_are_refused_and_nothing_is_recorded() {
    let mut session = open(b"BT /F1 12 Tf 40 200 Td (Hello) Tj /F0 12 Tf <00010007> Tj ET");
    let runs = session.read().text_runs;
    let refused = session.record_in_the_queue(in_family(runs, FontFamily::Courier));
    let error = refused.unwrap_err().to_string();
    let why = TextStyleRefusal::LettersMissing.to_string();
    assert!(error.contains(&why), "{error}");
    assert_eq!(session.document.pending_edits.undo_depth(), 0);
}

/// The letters pdfium draws are those of a page written in that font.
#[test]
fn it_is_painted_as_if_it_had_been_written_so() {
    let mut session = open(b"BT /F0 20 Tf 9 Tw 40 200 Td <00010003000200030001> Tj ET");
    give(&mut session, &["A B A"], FontFamily::Helvetica);
    let written = open(b"BT /F1 20 Tf 40 200 Td (A B A) Tj ET");
    assert_eq!(raster(session.save(), 0), raster(written.save(), 0));
}

/// The letter the subset lacks is in Helvetica already.
#[test]
fn a_line_written_in_two_fonts_stays_one_in_the_family_of_one_of_them() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
    for times in [1, 2] {
        let mut session = Session::open(std::fs::read(&path).unwrap());
        let runs = session.read().text_runs.into_iter();
        let item = { runs }.find(|run| run.text.starts_with("APERTURA"));
        let (item, after) = (item.unwrap(), "Dos pequeñas hojas".to_string());
        let mut start = item.bbox.x;
        let retype = Command::ReplaceTextRunContent { item, after };
        session.try_record(retype).unwrap();
        let parts = |session: &Session| {
            let runs = session.read().text_runs.into_iter();
            runs.filter(|run| "Dos pequeñas hojas".contains(&run.text))
                .collect::<Vec<_>>()
        };
        for _ in 0..times {
            (session.try_record(in_family(parts(&session), FontFamily::Helvetica))).unwrap();
        }
        (session.try_record(style(parts(&session), Some(24.0), None))).unwrap();
        let parts = parts(&Session::open(session.save()));
        assert_eq!(parts.len(), 3);
        for part in &parts {
            assert!(near(part.bbox.x, start), "{parts:?}");
            start += part.bbox.width;
        }
    }
}

/// The page written then does not tell which run it is: the file still does.
#[test]
fn a_look_is_read_after_another_text_is_moved() {
    let mut session = open(HELLO);
    (session.try_record(restyled(run(&session, "Hello"), BOLD))).unwrap();
    give(&mut session, &["Hello"], FontFamily::Courier);
    let item = run(&session, " world");
    let mut to = item.bbox;
    to.y = 100.0;
    (session.try_record(Command::MoveTextRun { item, to })).unwrap();
    let hello = run(&session, "Hello");
    assert_eq!(look_of(&session, &hello), BOLD);
    let (document, base) = (&session.document, &session.base);
    let sources = ImportedSources::none();
    let program = pdf_save::text_run_font_program_of(document, base, sources, &hello);
    assert_eq!(program.unwrap(), None);
}

/// Nothing tells two equal words in one place apart once the page is painted
/// in another order: neither is said to look like the other.
#[test]
fn of_two_equal_words_in_one_place_neither_is_taken_for_the_other() {
    let mut session = open(b"BT /F1 12 Tf 40 200 Td (Hello) Tj 0 0 Td (Hello) Tj ( world) Tj ET");
    let mut hellos = shown_runs(&session, "Hello");
    let red = hellos.pop().expect("two words");
    for (word, fill) in [(hellos, None), (vec![red], Some(RED))] {
        let mut command = in_family(word, FontFamily::Courier);
        if let Command::SetTextStyle { fill: asked, .. } = &mut command {
            *asked = fill;
        }
        session.try_record(command).expect("the word takes it");
    }
    let item = run(&session, " world");
    let to = Rect {
        y: 100.0,
        ..item.bbox
    };
    (session.try_record(Command::MoveTextRun { item, to })).unwrap();

    let words = shown_runs(&session, "Hello");
    assert_eq!(words.len(), 2);
    assert!(same(words[0].bbox, words[1].bbox));
    for word in words {
        let sources = ImportedSources::none();
        let style = pdf_save::text_run_style_of(&session.document, &session.base, sources, &word);
        assert!(style.is_err(), "{style:?}");
    }
}

/// A card asks how a text looks in both of these ways.
#[test]
fn the_family_is_shown_after_another_text_is_moved() {
    for (moved, y) in [(" world", 100.0), ("Hello", 60.0)] {
        let mut session = open(HELLO);
        give(&mut session, &["Hello"], FontFamily::Courier);
        let item = run(&session, moved);
        let to = Rect { y, ..item.bbox };
        (session.try_record(Command::MoveTextRun { item, to })).unwrap();
        let faces = [("Hello", "Courier"), (" world", "Helvetica")];
        for (text, face) in faces {
            assert_eq!(font_of(&session, text), face, "{moved}: {text}");
            let selection = Selection {
                runs: vec![run(&session, text)],
                ..Selection::default()
            };
            let (document, base) = (&session.document, &session.base);
            let sources = ImportedSources::none();
            let offer = pdf_save::selection_offer_of(document, base, sources, &selection);
            let styles = offer.text.expect("the page tells");
            assert_eq!(styles[0].style.base_font, face, "{moved}: {text}");
            assert_eq!(styles[0].style.font_size, 12.0);
        }
        let runs = [run(&session, "Hello")];
        let (document, base) = (&session.document, &session.base);
        let sources = ImportedSources::none();
        let retype =
            pdf_save::retype_text_block_of(document, base, sources, &runs, "Hola", false).unwrap();
        session.try_record(retype.unwrap()).unwrap();
        set(&mut session, &["Hola"], Some(20.0), Some(RED));
        assert_eq!(font_of(&session, "Hola"), "Courier");
    }
}
