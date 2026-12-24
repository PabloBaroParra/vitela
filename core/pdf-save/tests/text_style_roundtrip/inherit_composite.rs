//! New text next to text in a composite font (#976): it has the look of that,
//! in the closest standard font.

use super::format::{give, look_of, Format, BOLD_AND_LINE, PLAIN};
use super::inherit::{
    agrees_protected, model, plain, try_type, type_like, written, BELOW, PASSWORDS,
};
use super::*;

/// As Chrome writes a page: upside down, scaled twice, one piece of a line at a
/// time. The word is red, 20 high, and stands at (40, 200).
const CHROME: &[u8] = b".24 0 0 -.24 0 300 cm q 3.125 0 0 3.125 62.5 62.5 cm 1 0 0 RG 1 0 0 rg \
    BT /F0 26.6666667 Tf 1 0 0 -1 33.3333333 113.3333333 Tm <0001> Tj 18.6666667 0 Td <0002> Tj ET Q";
/// The size of it in the matrix, and its letters 1.5 apart.
const SCALED: &[u8] =
    b"q 1 0 0 rg BT .075 Tc /F0 1 Tf 20 0 0 20 40 200 Tm [<0001> -30 <0002>] TJ ET Q";
/// What the two codes read as with no `/ToUnicode`, byte by byte.
const UNREAD: &str = "\u{fffd}\u{fffd}\u{fffd}\u{fffd}";

const BOLD: TextRunLook = TextRunLook {
    bold: true,
    ..PLAIN
};

/// `content` on a page whose composite font is called `name`.
fn page(content: &[u8], name: &str, is_read: bool) -> Session {
    let bytes = file(&[content], false, dictionary! {});
    let mut file = lopdf::Document::load_mem(&bytes).unwrap();
    for object in file.objects.values_mut() {
        let Ok(dictionary) = object.as_dict_mut() else {
            continue;
        };
        if dictionary.has(b"CIDSystemInfo") {
            dictionary.set("BaseFont", name);
        }
        if let Ok(Object::Dictionary(fonts)) = dictionary.get_mut(b"Font") {
            let font = fonts.get_mut(b"F0").unwrap().as_dict_mut().unwrap();
            font.set("BaseFont", name);
            if !is_read {
                font.remove(b"ToUnicode");
            }
        }
    }
    let mut bytes = Vec::new();
    file.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

#[test]
fn it_looks_like_text_in_a_composite_font() {
    for (content, like, apart) in [(CHROME, "B", 0.0), (SCALED, "AB", 1.5)] {
        for (name, bold, italic) in [
            ("AAAAAA+ArialMT", false, false),
            ("BAAAAA+TimesNewRomanPS-BoldItalicMT", true, true),
        ] {
            let mut session = page(content, name, true);
            type_like(&mut session, (57.0, 170.0), "new", like);
            agrees(&session);
            assert_eq!(written(&session, "new"), (20.0, RED, apart, bold, italic));
            let shown = run(&session, "new");
            assert!(near(shown.bbox.x, 57.0) && near(shown.bbox.y, 170.0));
            assert!(near(shown.bbox.height, 20.0));

            session.undo();
            assert!(session.document.pending_edits.entries().is_empty());
            session.redo();
            assert_eq!(run(&session, "new"), shown);
        }
    }
}

#[test]
fn text_that_cannot_be_read_is_a_model_too() {
    let mut session = page(SCALED, "AAAAAA+Consolas-Bold", false);
    type_like(&mut session, BELOW, "new", UNREAD);
    agrees(&session);
    assert_eq!(written(&session, "new"), (20.0, RED, 1.5, true, false));
}

/// All that can be done to text of the app, by the queue alone, past a save
/// and in a protected file.
#[test]
fn it_is_edited_like_any_other() {
    for (is_protected, is_saved) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut session = page(SCALED, "AAAAAA+Georgia", true);
        if is_protected {
            session = session.protected(PASSWORDS);
        }
        let agrees = |session: &Session| {
            if is_protected {
                agrees_protected(session);
            } else {
                agrees(session);
            }
        };
        let saved = |session: Session| match (is_saved, is_protected) {
            (false, _) => session,
            (true, false) => Session::open(session.save()),
            (true, true) => Session::unlocked(session.save(), PASSWORDS),
        };
        type_like(&mut session, BELOW, "new", "AB");
        session = saved(session);
        let item = run(&session, "new");
        let after = "ñandú".to_string();
        let command = Command::ReplaceTextRunContent { item, after };
        session.record_in_the_queue(command).expect("retyped");
        agrees(&session);
        session = saved(session);
        let item = run(&session, "ñandú");
        let to = Rect {
            x: 100.0,
            y: 120.0,
            ..item.bbox
        };
        let command = Command::MoveTextRun { item, to };
        session.record_in_the_queue(command).expect("moved");
        agrees(&session);
        session = saved(session);
        let item = run(&session, "ñandú");
        assert!(near(item.bbox.x, 100.0) && near(item.bbox.y, 120.0));

        // What is typed next to it is in the same font, which is there once.
        type_like(&mut session, (105.0, 95.0), "next", "ñandú");
        agrees(&session);
        let names = ["ñandú", "next"].map(|text| run(&session, text).resource_font_name);
        assert_eq!(names, ["VText.Times-Roman", "VText.Times-Roman"]);

        let command = restyled(run(&session, "ñandú"), BOLD);
        session.record_in_the_queue(command).expect("bold");
        let command = style(vec![run(&session, "ñandú")], Some(30.0), Some(BLUE));
        session.record_in_the_queue(command).expect("bigger");
        agrees(&session);
        assert_eq!(look(&session, "ñandú"), (30.0, Some(BLUE)));
        assert!(look_of(&session, &run(&session, "ñandú")).bold);
        session = saved(session);
        if is_protected && !is_saved {
            // Unsaved text of a protected file is saved before it is deleted.
            continue;
        }
        for text in ["next", "ñandú"] {
            let command = Command::RemoveTextRun(run(&session, text));
            session.try_record(command).expect("deleted");
        }
        agrees(&session);
        assert_eq!(session.read().text_runs.len(), 1);
    }
}

#[test]
fn it_takes_a_format_and_goes_through_a_checkpoint() {
    let mut session = page(CHROME, "AAAAAA+ArialMT", true);
    type_like(&mut session, BELOW, "new", "A");
    let runs = vec![run(&session, "new")];
    let format = Format {
        look: Some(BOLD_AND_LINE),
        size: Some(9.0),
        fill: Some(BLUE),
        letters: Some(0.5),
    };
    give(&mut session, &runs, format);
    agrees(&session);
    let command = Command::RemoveTextRun(run(&session, "A"));
    session.record_after_checkpoint(command);
    agrees(&session);
    assert_eq!(look(&session, "new"), (9.0, Some(BLUE)));
    while pdf_save::checkpoint::undo(&mut session) {}
    assert_eq!(session.read().text_runs.len(), 2);
    agrees(&session);
}

/// Not in the font of the model, which may well have them.
#[test]
fn letters_no_standard_font_has_are_refused_as_before() {
    for text in ["\u{6f22}", "\u{416}"] {
        let mut session = page(CHROME, "AAAAAA+ArialMT", true);
        assert!(model(&session, FIRST, BELOW).is_some());
        let refused = try_type(&mut session, FIRST, BELOW, text).unwrap_err();
        let command = Command::InsertTextRun(plain(FIRST, BELOW, text));
        let as_before = session.record_in_the_queue(command).unwrap_err();
        assert_eq!(refused.to_string(), as_before.to_string());
        assert!(session.document.pending_edits.entries().is_empty());
    }
}

#[test]
fn the_nearest_text_is_the_one_whichever_its_font() {
    let both = |simple: f64, composite: f64| {
        format!(
            "q BT /F1 12 Tf 40 {simple} Td (Hello) Tj ET \
             BT /F0 12 Tf 40 {composite} Td <00010002> Tj ET Q"
        )
    };
    for (content, like, font) in [
        (both(190.0, 210.0), "Hello", "F1"),
        (both(210.0, 190.0), "AB", "VText.Helvetica"),
    ] {
        let mut session = page(content.as_bytes(), "AAAAAA+ArialMT", true);
        type_like(&mut session, BELOW, "new", like);
        agrees(&session);
        assert_eq!(run(&session, "new").resource_font_name, font);
    }
}

/// Bold and slant the page fakes are there once, and can be taken off.
#[test]
fn a_faked_style_is_a_real_one_in_the_new_text() {
    let faked =
        b"q 1 0 0 rg 1 0 0 RG .6 w 2 Tr BT /F0 20 Tf 1 0 .25 1 40 200 Tm <00010002> Tj ET Q";
    let mut session = page(faked, "AAAAAA+ArialMT", true);
    type_like(&mut session, BELOW, "new", "AB");
    agrees(&session);
    assert_eq!(written(&session, "new"), (20.0, RED, 0.0, true, true));
    let item = run(&session, "new");
    let of_the_face = run(&session, "new").bbox.width;
    // n, e and w of Helvetica-BoldOblique.
    assert!(near(of_the_face, 20.0 * (0.611 + 0.556 + 0.778)));
    assert_eq!(item.resource_font_name, "VText.Helvetica-BoldOblique");
}

/// The page leans it, and both the page and the text are turned.
#[test]
fn a_slant_of_the_page_is_not_in_the_new_text() {
    for content in [
        &b"q 1 0 0 rg 1 0 .25 1 0 0 cm BT /F0 20 Tf -10 200 Td <00010002> Tj ET Q"[..],
        b"q 1 0 0 rg 1 0 .1 1 0 0 cm BT /F0 20 Tf 1 0 .15 1 20 200 Tm <00010002> Tj ET Q",
        b"q 1 0 0 rg -.25 -1 1 0 0 0 cm BT /F0 20 Tf 0 1 -1 0 -200 -10 Tm <00010002> Tj ET Q",
    ] {
        let mut session = page(content, "AAAAAA+ArialMT", true);
        type_like(&mut session, BELOW, "new", "AB");
        agrees(&session);
        assert_eq!(written(&session, "new"), (20.0, RED, 0.0, false, true));
        let width = run(&session, "new").bbox.width;
        assert!(near(width, 20.0 * (0.556 + 0.556 + 0.722)), "{width}");
    }
}
