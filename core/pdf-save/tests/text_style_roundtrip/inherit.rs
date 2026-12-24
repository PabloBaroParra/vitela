//! New text in the look of the text it is typed next to (#974), through the
//! same pipeline: shown, saved, reopened and edited like any other.

use super::format::{give, look_of, Format, BOLD_AND_LINE, PLAIN};
use super::*;
use pdf_document::{FontKind, Orientation, PageSize};
use pdf_edit::TextModel;
use pdf_save::RecordError;

pub(super) const PASSWORDS: (&str, &str) = ("user", "owner");
/// A red word at 20 with its letters apart, and a plain one far from it.
const RED_WORD: &[u8] = b"BT 1 0 0 rg 1.5 Tc /F1 20 Tf 40 200 Td (Hello) Tj ET \
    0 g BT 0 Tc /F1 12 Tf 40 40 Td (far) Tj ET";
/// Under it, within its lines.
pub(super) const BELOW: (f64, f64) = (45.0, 170.0);
const NOWHERE: (f64, f64) = (250.0, 290.0);

/// What a shell composes with nothing to go by.
pub(super) fn plain(page: PageId, point: (f64, f64), text: &str) -> TextRun {
    TextRun {
        id: pdf_document::ContentItemId(0),
        page,
        bbox: Rect {
            x: point.0,
            y: point.1,
            width: 150.0,
            height: 14.0,
        },
        resource_font_name: "Plain".to_string(),
        font_kind: FontKind::Standard14,
        text: text.to_string(),
    }
}

pub(super) fn model(session: &Session, page: PageId, point: (f64, f64)) -> Option<TextModel> {
    let sources = ImportedSources::none();
    pdf_save::text_model_of(
        &session.document,
        &session.base,
        sources,
        page,
        point,
        |_| true,
    )
    .unwrap()
}

pub(super) fn try_type(
    session: &mut Session,
    page: PageId,
    point: (f64, f64),
    text: &str,
) -> Result<(), RecordError> {
    let model = model(session, page, point);
    pdf_save::record_inserted_text(
        &mut session.document,
        &session.base,
        ImportedSources::none(),
        plain(page, point, text),
        model.as_ref(),
    )
}

/// Types `text` at `point`, as the shell does, in the look of `like`.
pub(super) fn type_like(session: &mut Session, point: (f64, f64), text: &str, like: &str) {
    let found = model(session, FIRST, point).expect("a text to look like");
    assert_eq!(found.run.text, like);
    try_type(session, FIRST, point, text).expect("typed");
}

/// Size, colour, letter spacing, bold and italic of `text`, as written.
pub(super) fn written(session: &Session, text: &str) -> (f64, [f64; 3], f64, bool, bool) {
    let saved = Session::open(session.save());
    let run = run(&saved, text);
    let sources = ImportedSources::none();
    let style = pdf_save::text_run_style_of(&saved.document, &saved.base, sources, &run);
    let style = style.unwrap().expect("a style");
    let look = look_of(&saved, &run);
    let round = |value: f64| (value * 1e6).round() / 1e6;
    (
        round(style.font_size),
        style.fill_rgb.map(round),
        round(style.char_spacing),
        look.bold,
        look.italic,
    )
}

/// The page shown and the page of a protected file saved, run for run.
pub(super) fn agrees_protected(session: &Session) {
    let saved = Session::unlocked(session.save(), PASSWORDS);
    let (shown, saved) = (session.read().text_runs, saved.read().text_runs);
    assert_eq!(shown.len(), saved.len(), "{shown:?} {saved:?}");
    for run in &shown {
        let there =
            (saved.iter()).any(|other| other.text == run.text && same(other.bbox, run.bbox));
        assert!(there, "{run:?} is not in {saved:?}");
    }
}

pub(super) fn apply(session: &mut Session, command: Command) {
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, command));
    session.document.pending_edits = log;
}

fn bold(session: &mut Session, text: &str) {
    let run = run(session, text);
    let look = TextRunLook {
        bold: true,
        ..PLAIN
    };
    session.try_record(restyled(run, look)).expect("bold");
}

#[test]
fn it_looks_like_the_text_next_to_it_and_stands_where_it_was_pressed() {
    let mut session = open(RED_WORD);
    type_like(&mut session, BELOW, "new", "Hello");
    agrees(&session);

    assert_eq!(written(&session, "new"), written(&session, "Hello"));
    assert_eq!(written(&session, "new").0, 20.0);
    let shown = run(&session, "new");
    assert!(near(shown.bbox.x, 45.0) && near(shown.bbox.y, 170.0));
    assert!(near(shown.bbox.height, 20.0));
    assert_eq!(shown.resource_font_name, "F1");
}

#[test]
fn with_nothing_near_it_is_what_it_always_was() {
    let mut session = open(RED_WORD);
    assert!(model(&session, FIRST, NOWHERE).is_none());
    try_type(&mut session, FIRST, NOWHERE, "new").expect("typed");

    let command = Command::InsertTextRun(plain(FIRST, NOWHERE, "new"));
    assert_eq!(session.document.pending_edits.entries(), [command]);
    agrees(&session);
}

/// The font of the model is on another page.
#[test]
fn what_cannot_be_written_in_the_look_is_written_plainly() {
    let other = open(b"BT /F1 20 Tf 40 200 Td (Hello) Tj ET");
    let mut like = model(&other, FIRST, BELOW).expect("a text to look like");
    like.run.resource_font_name = "Elsewhere".to_string();
    let mut session = open(RED_WORD);
    let text = plain(FIRST, BELOW, "new");
    let sources = ImportedSources::none();
    let (document, base) = (&mut session.document, &session.base);
    pdf_save::record_inserted_text(document, base, sources, text.clone(), Some(&like))
        .expect("typed");
    assert_eq!(
        session.document.pending_edits.entries(),
        [Command::InsertTextRun(text)]
    );
    agrees(&session);
}

/// No font of the core has it, so it was always refused.
#[test]
fn what_no_look_can_write_is_refused_as_before() {
    let mut session = open(RED_WORD);
    let refused = try_type(&mut session, FIRST, BELOW, "\u{6f22}").unwrap_err();
    let mut before = open(RED_WORD);
    let command = Command::InsertTextRun(plain(FIRST, BELOW, "\u{6f22}"));
    let as_before = before.record_in_the_queue(command).unwrap_err();
    assert_eq!(refused.to_string(), as_before.to_string());
    assert!(session.document.pending_edits.entries().is_empty());
}

/// It is shown as one, and is two on the page.
#[test]
fn a_letter_its_font_lacks_is_in_the_box() {
    let mut session = open(b"BT /F3 20 Tf 40 200 Td (Hello) Tj ET");
    type_like(&mut session, BELOW, "a\u{2022}b", "Hello");
    let shown = run(&session, "a\u{2022}b").bbox;
    let saved = Session::open(session.save()).read().text_runs;
    let last = saved.last().unwrap().bbox;
    assert!(near(last.x + last.width, shown.x + shown.width));
}

/// Unsaved text is text of the page, however it came to be there or to look
/// as it does.
#[test]
fn text_not_saved_yet_is_a_model_too() {
    type Step = fn(&mut Session);
    let steps: [(&str, Step); 7] = [
        ("typed", |session| {
            type_like(session, BELOW, "typed", "Hello")
        }),
        ("plain", |session| {
            session.record(Command::InsertTextRun(plain(FIRST, BELOW, "plain")))
        }),
        ("Again", |session| {
            let item = run(session, "Hello");
            session.record(Command::ReplaceTextRunContent {
                item,
                after: "Again".to_string(),
            })
        }),
        ("Hello", |session| bold(session, "Hello")),
        ("Hello", |session| {
            set(session, &["Hello"], Some(16.0), Some(BLUE))
        }),
        ("Hello", |session| {
            let item = run(session, "Hello");
            let to = Rect {
                x: 45.0,
                y: 150.0,
                ..item.bbox
            };
            session.record(Command::MoveTextRun { item, to })
        }),
        ("Hello", |session| {
            let selection = Selection {
                runs: vec![run(session, "Hello")],
                ..Selection::default()
            };
            session.paste(FIRST, &selection, 45.0, 185.0);
        }),
    ];
    for (at, (like, step)) in steps.into_iter().enumerate() {
        let mut session = open(RED_WORD);
        step(&mut session);
        type_like(&mut session, (48.0, 160.0), "new", like);
        agrees(&session);
        assert_eq!(written(&session, "new"), written(&session, like), "{at}");
    }
}

/// What it was like is somebody else's text, and goes its own way: also where
/// the queue can never be written into the file under way.
#[test]
fn what_becomes_of_the_model_is_nothing_to_it() {
    type Edit = fn(TextRun) -> Command;
    let edits: [Edit; 6] = [
        |item| Command::ReplaceTextRunContent {
            item,
            after: "Bye".to_string(),
        },
        |item| Command::MoveTextRun {
            to: Rect {
                x: 200.0,
                y: 100.0,
                ..item.bbox
            },
            item,
        },
        |item| {
            restyled(
                item,
                TextRunLook {
                    bold: true,
                    ..PLAIN
                },
            )
        },
        |item| style(vec![item.clone()], Some(9.0), Some(BLUE)),
        Command::RemoveTextRun,
        |item| Command::Batch(vec![Command::RemoveTextRun(item)]),
    ];
    for (at, edit) in edits.into_iter().enumerate() {
        for is_protected in [false, true] {
            let mut session = open(RED_WORD);
            if is_protected {
                session = session.protected(PASSWORDS);
            }
            type_like(&mut session, BELOW, "new", "Hello");
            let before = run(&session, "new");
            let command = edit(run(&session, "Hello"));
            if is_protected {
                let recorded = session.record_in_the_queue(command);
                recorded.unwrap_or_else(|error| panic!("{at}: {error}"));
                agrees_protected(&session);
            } else {
                session.try_record(command).expect("the model is edited");
                agrees(&session);
                assert_eq!(written(&session, "new").0, 20.0);
                assert_eq!(written(&session, "new").1, RED);
            }
            assert!(same(run(&session, "new").bbox, before.bbox), "{at}");
        }
    }
}

/// The same for a model that is not saved either: an edit of it goes into the
/// entry it came from, before the new text.
#[test]
fn a_model_typed_just_before_can_be_edited_under_it() {
    for is_protected in [false, true] {
        let mut session = open(RED_WORD);
        if is_protected {
            session = session.protected(PASSWORDS);
        }
        type_like(&mut session, BELOW, "first", "Hello");
        type_like(&mut session, (45.0, 145.0), "second", "first");
        let item = run(&session, "first");
        let to = Rect {
            x: 60.0,
            ..item.bbox
        };
        let command = Command::MoveTextRun { item, to };
        session.record_in_the_queue(command).expect("moved");
        let item = run(&session, "first");
        assert!(near(item.bbox.x, 60.0));
        let after = "a longer one".to_string();
        let command = Command::ReplaceTextRunContent { item, after };
        session.record_in_the_queue(command).expect("retyped");
        assert_eq!(session.document.pending_edits.entries().len(), 2);
        assert!(near(run(&session, "a longer one").bbox.x, 60.0));
        assert!(near(run(&session, "second").bbox.x, 45.0));
        if is_protected {
            agrees_protected(&session);
        } else {
            agrees(&session);
        }
    }
}

/// All that is done to unsaved text can be done to this, without a save.
#[test]
fn it_is_edited_before_it_is_saved_like_any_other() {
    for is_protected in [false, true] {
        let mut session = open(RED_WORD);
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
        type_like(&mut session, BELOW, "new", "Hello");
        let item = run(&session, "new");
        let after = "newer".to_string();
        let command = Command::ReplaceTextRunContent { item, after };
        session.record_in_the_queue(command).expect("retyped");
        agrees(&session);
        let item = run(&session, "newer");
        assert_eq!(session.document.pending_edits.entries().len(), 1, "folded");
        let to = Rect {
            x: 100.0,
            y: 120.0,
            ..item.bbox
        };
        let command = Command::MoveTextRun { item, to };
        session.record_in_the_queue(command).expect("moved");
        agrees(&session);
        let item = run(&session, "newer");
        assert!(near(item.bbox.x, 100.0) && near(item.bbox.y, 120.0));
        assert_eq!(session.document.pending_edits.entries().len(), 1, "folded");

        let command = restyled(item, BOLD_AND_LINE);
        session.record_in_the_queue(command).expect("bold");
        agrees(&session);
        let command = style(vec![run(&session, "newer")], Some(30.0), Some(BLUE));
        session.record_in_the_queue(command).expect("bigger");
        agrees(&session);
        assert_eq!(look(&session, "newer"), (30.0, Some(BLUE)));
    }
}

#[test]
fn it_is_deleted_and_formatted_before_it_is_saved() {
    let mut session = open(RED_WORD);
    type_like(&mut session, BELOW, "new", "Hello");
    let runs = vec![run(&session, "new")];
    let format = Format {
        look: Some(BOLD_AND_LINE),
        size: Some(9.0),
        fill: Some(BLUE),
        letters: Some(0.5),
    };
    give(&mut session, &runs, format);
    agrees(&session);
    let command = Command::RemoveTextRun(run(&session, "new"));
    session.try_record(command).expect("deleted");
    agrees(&session);
    assert_eq!(session.read().text_runs.len(), 2);
}

/// Bold text gives bold text, which can be made light again: the toggle has
/// to know that it is.
#[test]
fn it_is_known_to_be_bold_before_it_is_saved() {
    let mut session = open(RED_WORD);
    bold(&mut session, "Hello");
    type_like(&mut session, BELOW, "new", "Hello");
    let item = run(&session, "new");
    assert!(look_of(&session, &item).bold);
    assert_eq!(
        look_of(&session, &item),
        look_of(&Session::open(session.save()), &item_saved(&session))
    );
    // And its size, its colour and its font are told where it is opened.
    let sources = ImportedSources::none();
    let style = pdf_save::text_run_style_of(&session.document, &session.base, sources, &item);
    let style = style.unwrap().expect("a style");
    assert_eq!((style.font_size, style.fill_rgb), (20.0, RED));
    assert!(near(style.char_spacing, 1.5), "{style:?}");
}

fn item_saved(session: &Session) -> TextRun {
    run(&Session::open(session.save()), "new")
}

#[test]
fn it_is_one_step_to_undo_and_to_redo() {
    let mut session = open(RED_WORD);
    type_like(&mut session, BELOW, "new", "Hello");
    let shown = run(&session, "new");
    session.undo();
    assert_eq!(session.read().text_runs.len(), 2);
    session.redo();
    assert_eq!(run(&session, "new"), shown);
    agrees(&session);
}

/// Past a checkpoint it is text of the file, and the next is typed like it.
#[test]
fn it_goes_through_a_checkpoint() {
    let mut session = open(RED_WORD);
    type_like(&mut session, BELOW, "new", "Hello");
    let item = run(&session, "far");
    let to = Rect {
        x: 100.0,
        ..item.bbox
    };
    session.record_after_checkpoint(Command::MoveTextRun { item, to });
    type_like(&mut session, (45.0, 145.0), "next", "new");
    agrees(&session);
    assert_eq!(written(&session, "next"), written(&session, "Hello"));
    while pdf_save::checkpoint::undo(&mut session) {}
    assert_eq!(session.read().text_runs.len(), 2);
    agrees(&session);
}

/// A page with no file behind it, where nothing can be checked against one.
#[test]
fn on_a_new_page_it_looks_like_what_was_typed_there() {
    let mut session = open(RED_WORD);
    let command = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .expect("a page");
    apply(&mut session, command);
    let blank = session.document.pages[1].id;
    assert!(model(&session, blank, BELOW).is_none());
    try_type(&mut session, blank, BELOW, "one").expect("typed");
    let item = run_on(&session, blank, "one");
    let command = style(vec![item], Some(30.0), Some(BLUE));
    session.try_record(command).expect("bigger");
    let found = model(&session, blank, (45.0, 130.0)).expect("what was typed");
    assert_eq!((found.style.font_size, found.style.fill_rgb), (30.0, BLUE));
    try_type(&mut session, blank, (45.0, 130.0), "two").expect("typed");
    let item = run_on(&session, blank, "two");
    let after = "three".to_string();
    let command = Command::ReplaceTextRunContent { item, after };
    session.record_in_the_queue(command).expect("retyped");
    let shown = run_on(&session, blank, "three");
    let saved = Session::open(session.save());
    let there = run_on(&saved, PageId(1), "three");
    assert!(same(there.bbox, shown.bbox), "{there:?} {shown:?}");
    assert!(near(there.bbox.height, 30.0));
}

/// Shown on the page as it is told: not cut off by what the text it is like
/// is cut off by, and in its colour.
#[test]
fn the_page_shows_it() {
    let mut session =
        open(b"q 30 190 100 40 re W n 1 0 0 rg BT /F1 20 Tf 40 200 Td (HHHH) Tj ET Q");
    type_like(&mut session, BELOW, "HHHH", "HHHH");
    let (width, height, pixels) = raster(session.save(), 0);
    let red_in = |from: f64, to: f64| {
        let mut red = 0;
        for y in (height as f64 - to) as usize..(height as f64 - from) as usize {
            for x in 40..110 {
                let at = (y * width + x) * 4;
                red += usize::from(pixels[at] > 200 && pixels[at + 1] < 60);
            }
        }
        red
    };
    let (new, old) = (red_in(170.0, 190.0), red_in(195.0, 215.0));
    assert!(new > 50 && new.abs_diff(old) < old / 4, "{new} {old}");
}

/// The page is turned, by the file or since it was opened.
#[test]
fn on_a_turned_page_it_reads_as_its_model_does() {
    for since_opened in [false, true] {
        let content = b"BT 1 0 0 rg /F1 20 Tf 0 1 -1 0 100 100 Tm (Hello) Tj ET";
        let turned = dictionary! { "Rotate" => if since_opened { 0 } else { 90 } };
        let mut session = Session::open(file(&[content], false, turned));
        if since_opened {
            assert!(model(&session, FIRST, (130.0, 105.0)).is_none());
            let command = Command::RotatePage {
                page: FIRST,
                delta_degrees: 90,
            };
            apply(&mut session, command);
        }
        type_like(&mut session, (130.0, 105.0), "new", "Hello");
        agrees(&session);
        let new = run(&session, "new").bbox;
        // Up the page, its lower edge as the reader sees it at the press.
        assert!(
            near(new.x + new.width, 130.0) && near(new.y, 105.0),
            "{new:?}"
        );
        assert!(near(new.width, 20.0) && new.height > new.width, "{new:?}");
    }
}

/// With a style on it, it is an entry of its own that the next edit follows.
/// The words are as long as they are with the letters apart, slanted too.
#[test]
fn it_is_typed_again_after_it_was_given_a_style() {
    let slanted: &[u8] = b"BT 1 0 0 rg 1.5 Tc 80 Tz /F1 20 Tf 1 0 0.2 1 40 200 Tm (Hello) Tj ET";
    for content in [RED_WORD, slanted] {
        type Edit = fn(TextRun, TextRunLook) -> Command;
        let edits: [Edit; 3] = [
            |item, from| Command::RestyleTextRun {
                item,
                from,
                to: TextRunLook {
                    bold: true,
                    underline: true,
                    ..from
                },
            },
            |item, _| style(vec![item], None, Some(BLUE)),
            |item, _| style(vec![item], Some(30.0), None),
        ];
        for (at, edit) in edits.into_iter().enumerate() {
            let mut session = open(content);
            type_like(&mut session, BELOW, "new", "Hello");
            let item = run(&session, "new");
            let look = look_of(&session, &item);
            let command = edit(item, look);
            session.record_in_the_queue(command).expect("styled");
            agrees(&session);
            let item = run(&session, "new");
            let after = "a newer one".to_string();
            let command = Command::ReplaceTextRunContent { item, after };
            if let Err(error) = session.record_in_the_queue(command.clone()) {
                panic!("{at}: {error}");
            }
            agrees(&session);
        }
    }
}

/// The font of the model is one an edit in the queue put on the page, and
/// deleted in the same entry it is there no more: the new text has it still.
#[test]
fn it_keeps_a_font_the_page_lost() {
    let content = b"BT 1 0 0 rg /F0 20 Tf 40 200 Td <00010002> Tj ET";
    let mut file = lopdf::Document::load_mem(&file(&[content], false, dictionary! {})).unwrap();
    for object in file.objects.values_mut() {
        // Or the page would have the font put in already.
        if let Some(fonts) = (object.as_dict_mut().ok()).and_then(|all| all.get_mut(b"Font").ok()) {
            fonts.as_dict_mut().unwrap().remove(b"F1");
        }
    }
    let mut bytes = Vec::new();
    file.save_to(&mut bytes).unwrap();
    let mut session = Session::open(bytes).protected(PASSWORDS);
    let item = run(&session, "AB");
    let after = "Hello".to_string();
    let command = Command::ReplaceTextRunWithInsertedFont { item, after };
    session.record_in_the_queue(command).expect("retyped");
    type_like(&mut session, BELOW, "new", "Hello");
    let before = run(&session, "new");
    let command = Command::RemoveTextRun(run(&session, "Hello"));
    session.record_in_the_queue(command).expect("deleted");
    assert_eq!(session.read().text_runs, [before]);
    agrees_protected(&session);
    // Written twice, it is still one font of the page.
    type_like(&mut session, (45.0, 145.0), "newer", "new");
    let names = [run(&session, "new"), run(&session, "newer")].map(|run| run.resource_font_name);
    assert_eq!(names[0], names[1]);
    agrees_protected(&session);
}

/// The word next to it was pasted, in a standard font this page does not have:
/// given a colour, and typed again, the new text is as long as that font is.
#[test]
fn it_is_typed_again_in_the_font_it_brought() {
    for name in ["Times-Roman", "Courier"] {
        let word = b"BT /F1 20 Tf 40 200 Td (Hello) Tj ET";
        let bytes = file(&[word], false, dictionary! {});
        let mut other = lopdf::Document::load_mem(&bytes).unwrap();
        for object in other.objects.values_mut() {
            let fonts = object.as_dict_mut().and_then(|dict| dict.get_mut(b"Font"));
            if let Ok(Object::Dictionary(fonts)) = fonts {
                let font = fonts.get_mut(b"F1").unwrap().as_dict_mut().unwrap();
                font.set("BaseFont", name);
            }
        }
        let mut bytes = Vec::new();
        other.save_to(&mut bytes).unwrap();
        let other = Session::open(bytes);
        let word = Selection {
            runs: vec![run(&other, "Hello")],
            ..Selection::default()
        };
        let sources = ImportedSources::none();
        let clip = pdf_save::checkpoint::copy_selection(&other, sources, &word).unwrap();

        for is_protected in [false, true] {
            let mut session = open(b"BT /F1 12 Tf 40 40 Td (far) Tj ET");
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
            session.paste_clip(FIRST, clip.clone(), 40.0, 215.0);
            type_like(&mut session, BELOW, "new", "Hello");
            agrees(&session);
            let command = style(vec![run(&session, "new")], None, Some(BLUE));
            session.record_in_the_queue(command).expect("blue");
            let item = run(&session, "new");
            let after = "Willing".to_string();
            let command = Command::ReplaceTextRunContent { item, after };
            session.record_in_the_queue(command).expect("retyped");
            agrees(&session);
            let item = run(&session, "Willing");
            let to = Rect {
                x: 90.0,
                ..item.bbox
            };
            let command = Command::MoveTextRun { item, to };
            session.record_in_the_queue(command).expect("moved");
            agrees(&session);
        }
    }
}
