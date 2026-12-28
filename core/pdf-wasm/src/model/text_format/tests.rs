use super::*;
use crate::model::{pdfs, TextStyleChange};
use lopdf::dictionary;
use pdf_edit::TextStyleRefusal;
use pdf_manip::OpenCredentials;

/// The page the Linux shell tests this on: a red heading at 30 with its
/// letters 1 point apart, a black line at 12, a paragraph of three lines at
/// 10, and a square.
const PAGE: &[u8] = b"1 0 0 rg BT /F1 30 Tf 1 Tc 100 700 Td (Source) Tj ET \
    0 g BT /F1 12 Tf 0 Tc 100 600 Td (Target words) Tj ET \
    BT /F1 10 Tf 12 TL 100 500 Td (The first line of it) Tj \
    T* (the second line of) Tj T* (the third) Tj ET \
    0 0 1 rg 400 300 60 40 re f";
const LINES: [&str; 3] = ["The first line of it", "the second line of", "the third"];
const RED: [u8; 3] = [255, 0, 0];
const BLACK: [u8; 3] = [0, 0, 0];

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn page() -> DocumentModel {
    open(&pdfs::content_document_with(PAGE))
}

fn ids(model: &DocumentModel, page: u32, texts: &[&str]) -> Vec<u64> {
    let runs = model.read_page_content(page).expect("reads").runs;
    (texts.iter())
        .map(|text| {
            let found = runs.iter().find(|run| run.text == *text);
            found
                .unwrap_or_else(|| panic!("no {text:?} in {runs:?}"))
                .id
        })
        .collect()
}

fn members(model: &DocumentModel, page: u32, texts: &[&str]) -> ContentMembers {
    ContentMembers {
        runs: ids(model, page, texts),
        ..ContentMembers::default()
    }
}

fn copy(model: &DocumentModel, texts: &[&str]) -> TextFormat {
    let copied = model.copy_text_format(0, &ids(model, 0, texts));
    copied.expect("copies")
}

/// Gives `format` to the texts, which has to change them, and gives back what
/// they say by the ids they have after it.
fn give(model: &mut DocumentModel, page: u32, texts: &[&str], format: &TextFormat) -> Vec<String> {
    let asked = members(model, page, texts);
    let given = model.give_text_format(page, &asked, format).expect("gives");
    assert!(given.changed);
    let now = given.members.expect("all still there").runs;
    let runs = model.read_page_content(page).expect("reads").runs;
    (now.iter())
        .map(|id| runs.iter().find(|run| run.id == *id).unwrap().text.clone())
        .collect()
}

/// How one text is written, the numbers to two decimals.
#[derive(Debug, PartialEq)]
struct Written {
    size: f64,
    letters: f64,
    fill: [u8; 3],
    bold: bool,
    italic: bool,
    underline: bool,
}

const fn plain(size: f64, letters: f64, fill: [u8; 3]) -> Written {
    Written {
        size,
        letters,
        fill,
        bold: false,
        italic: false,
        underline: false,
    }
}

fn written(model: &DocumentModel, page: u32, text: &str) -> Written {
    let ids = ids(model, page, &[text]);
    let offer = model.text_offer(page, &ids).expect("reads");
    let run = offer.expect("the page can say").runs.remove(0);
    let look = model.text_run_look(page, ids[0]).expect("reads");
    let look = look.expect("its look").look;
    let two = |points: f64| (points * 100.0).round() / 100.0 + 0.0;
    Written {
        size: two(run.style.font_size),
        letters: two(run.letter_spacing),
        fill: (run.style.fill_rgb).map(|channel| (channel * 255.0).round() as u8),
        bold: look.bold,
        italic: look.italic,
        underline: look.underline,
    }
}

fn restyle(model: &mut DocumentModel, text: &str, bold: bool, italic: bool, underline: bool) {
    let edit = crate::model::TextRunEdit::Restyle {
        page: 0,
        runs: ids(model, 0, &[text]),
        look: TextRunLook {
            bold,
            italic,
            underline,
            strike: false,
        },
    };
    model.apply_text_run_edit(edit).expect("restyles");
}

fn steps(model: &mut DocumentModel) -> usize {
    let mut undone = 0;
    while model.undo() {
        undone += 1;
    }
    (0..undone).for_each(|_| assert!(model.redo()));
    undone
}

fn reopened(model: &DocumentModel) -> DocumentModel {
    open(&model.save_to_bytes(false).expect("saves"))
}

#[test]
fn the_format_is_the_size_the_letters_the_colour_and_the_style() {
    let mut model = page();
    let format = TextFormat {
        size: Some(30.0),
        letter_spacing: Some(1.0),
        fill: Some(RED),
        bold: Some(false),
        italic: Some(false),
        underline: Some(false),
    };
    assert_eq!(copy(&model, &["Source"]), format);
    restyle(&mut model, "Source", true, false, true);
    let styled = TextFormat {
        bold: Some(true),
        underline: Some(true),
        ..format
    };
    assert_eq!(copy(&model, &["Source"]), styled);
    assert_eq!(steps(&mut model), 1, "copying is no edit");
}

#[test]
fn giving_it_is_one_step_the_save_writes_and_undo_takes_back_whole() {
    let mut model = page();
    restyle(&mut model, "Source", true, true, true);
    let format = copy(&model, &["Source"]);
    let revision = model.paint_revision();
    let now = give(&mut model, 0, &["Target words"], &format);
    assert_eq!(now, ["Target words"]);
    assert!(model.preview_stale());
    assert_ne!(model.paint_revision(), revision);
    assert_eq!(steps(&mut model), 2);
    let given = Written {
        bold: true,
        italic: true,
        underline: true,
        ..plain(30.0, 1.0, RED)
    };
    for model in [&model, &reopened(&model)] {
        assert_eq!(written(model, 0, "Target words"), given);
        assert_eq!(written(model, 0, "Source"), given, "what it came from");
    }
    assert!(model.undo());
    let before = plain(12.0, 0.0, BLACK);
    assert_eq!(written(&model, 0, "Target words"), before);
    assert!(model.redo());
    assert_eq!(written(&model, 0, "Target words"), given);
}

#[test]
fn a_paragraph_takes_it_whole_and_stays_one() {
    let mut model = page();
    let format = TextFormat {
        size: Some(20.0),
        ..copy(&model, &["Source"])
    };
    let asked = [LINES[2], LINES[0], LINES[1]];
    assert_eq!(give(&mut model, 0, &asked, &format), asked);
    assert_eq!(steps(&mut model), 1);
    let blocks = model.read_paragraph_blocks(0).unwrap();
    let block = (blocks.iter()).find(|block| block.text.starts_with("The first"));
    let block = block.expect("still a paragraph");
    assert_eq!(block.text, LINES.join("\n"));
    assert_eq!(block.leading, Some(24.0), "it grows with the letters");
    for line in LINES {
        assert_eq!(written(&model, 0, line), plain(20.0, 1.0, RED));
    }
}

#[test]
fn it_goes_to_another_page_and_to_another_document() {
    let mut model = open(&pdfs::content_document_pages(2));
    let red = TextStyleChange {
        size: Some(18.0),
        fill: Some(RED),
        ..TextStyleChange::default()
    };
    let hello = members(&model, 0, &["Hello"]);
    model.set_text_style(0, &hello, red).unwrap();
    let format = copy(&model, &["Hello"]);
    assert_eq!(give(&mut model, 1, &["Hello"], &format), ["Hello"]);
    assert_eq!(written(&model, 1, "Hello"), plain(18.0, 0.0, RED));

    let mut other = page();
    give(&mut other, 0, &["Target words"], &format);
    assert_eq!(written(&other, 0, "Target words"), plain(18.0, 0.0, RED));
}

#[test]
fn what_differs_along_the_source_is_left_out_and_leaves_what_the_target_has() {
    let mut model = page();
    let both = copy(&model, &["Source", "Target words"]);
    let neither = TextFormat {
        bold: Some(false),
        italic: Some(false),
        underline: Some(false),
        ..TextFormat::default()
    };
    assert_eq!(both, neither);
    restyle(&mut model, LINES[0], true, false, false);
    give(&mut model, 0, &[LINES[0]], &both);
    assert_eq!(written(&model, 0, LINES[0]), plain(10.0, 0.0, BLACK));
}

#[test]
fn texts_with_nothing_in_common_have_no_format_to_copy() {
    let mut model = page();
    restyle(&mut model, "Source", true, true, true);
    let texts = ids(&model, 0, &["Source", "Target words"]);
    let refused = model.copy_text_format(0, &texts).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::FormatRefused(FormatBlock::Mixed));
    assert_eq!(refused.kind.name(), "FormatMixed");
}

#[test]
fn text_that_looks_so_already_records_nothing() {
    let mut model = page();
    let asked = members(&model, 0, &["Target words"]);
    let format = copy(&model, &["Target words"]);
    let given = model.give_text_format(0, &asked, &format).unwrap();
    assert!(!given.changed);
    assert_eq!(given.members, Some(asked));
    assert!(!model.can_undo());
}

/// Only the style changes, so it goes into the restyle its run is queued
/// with; the runs are still told, and by the same ids.
#[test]
fn a_style_alone_that_folds_into_an_older_restyle_still_names_the_text() {
    let mut model = page();
    restyle(&mut model, "Target words", true, false, false);
    let size = TextStyleChange {
        size: Some(20.0),
        ..TextStyleChange::default()
    };
    let source = members(&model, 0, &["Source"]);
    model.set_text_style(0, &source, size).unwrap();
    let format = TextFormat {
        italic: Some(true),
        ..TextFormat::default()
    };
    let now = give(&mut model, 0, &["Target words"], &format);
    assert_eq!(now, ["Target words"]);
    let look = written(&model, 0, "Target words");
    assert!(look.bold && look.italic, "{look:?}");
}

#[test]
fn several_texts_that_only_change_style_are_told_too() {
    let mut model = page();
    let format = TextFormat {
        bold: Some(true),
        ..TextFormat::default()
    };
    let texts = [LINES[1], "Target words"];
    assert_eq!(give(&mut model, 0, &texts, &format), texts);
    assert_eq!(steps(&mut model), 1);
    assert!(texts.iter().all(|text| written(&model, 0, text).bold));
}

#[test]
fn pasted_text_takes_it_by_the_names_a_checkpoint_gives() {
    let mut model = page();
    let format = copy(&model, &["Source"]);
    let clip = members(&model, 0, &LINES);
    let clip = model.copy_content_selection(0, &clip, false).unwrap();
    model.paste_content(0, clip, (300.0, 640.0)).unwrap();
    let runs = model.read_page_content(0).unwrap().runs;
    let pasted = runs.iter().filter(|run| run.pending).map(|run| run.id);
    let asked = ContentMembers {
        runs: pasted.collect(),
        ..ContentMembers::default()
    };
    assert_eq!(asked.runs.len(), 3);
    let base = model.content_base_generation();
    let given = model.give_text_format(0, &asked, &format).unwrap();
    assert_ne!(model.content_base_generation(), base);
    let now = given.members.expect("told apart").runs;
    let offer = model.text_offer(0, &now).unwrap().unwrap();
    assert!((offer.runs.iter()).all(|run| (run.style.font_size - 30.0).abs() < 1e-6));
    assert_eq!(written(&model, 0, "Target words"), plain(12.0, 0.0, BLACK));
}

#[test]
fn what_is_selected_with_the_text_keeps_its_place_in_the_selection() {
    let mut model = page();
    let format = copy(&model, &["Source"]);
    let square = model.read_page_content(0).unwrap().paths[0].clone();
    let asked = ContentMembers {
        paths: vec![square.id],
        ..members(&model, 0, &["Target words"])
    };
    let given = model.give_text_format(0, &asked, &format).unwrap();
    let now = given.members.expect("all told");
    let paths = model.read_page_content(0).unwrap().paths;
    let path = paths.iter().find(|path| path.id == now.paths[0]);
    assert_eq!(path.unwrap().bbox, square.bbox);
}

fn refused(model: &mut DocumentModel, target: &str, format: &TextFormat) -> EngineError {
    let asked = members(model, 0, &[target]);
    let refused = model.give_text_format(0, &asked, format).unwrap_err();
    assert!(!model.can_undo(), "nothing changes");
    refused
}

#[test]
fn text_that_cannot_take_it_says_why_and_stays() {
    let ghost = b" BT 3 Tr 0 Tc /F1 20 Tf 100 400 Td (Ghost) Tj ET";
    let mut model = open(&pdfs::content_document_with(&[PAGE, ghost].concat()));
    let format = copy(&model, &["Source"]);
    let why = refused(&mut model, "Ghost", &format);
    assert_eq!(why.text_style, Some(TextStyleRefusal::Invisible));
}

/// Letters 30 points apart in text at 30 are too far apart in one that stays
/// at 12.
#[test]
fn letters_too_far_apart_for_the_size_say_so() {
    let mut model = page();
    let format = TextFormat {
        letter_spacing: Some(30.0),
        ..TextFormat::default()
    };
    let why = refused(&mut model, "Target words", &format).text_style;
    assert_eq!(why, Some(TextStyleRefusal::LetterSpacingOutOfRange));
}

#[test]
fn a_font_that_is_bold_or_italic_itself_is_not_made_plain() {
    let content = [PAGE, b" BT /F2 20 Tf 0 Tc 100 400 Td (Heavy) Tj ET"].concat();
    let cases = [
        ("Helvetica-Bold", FormatBlock::BoldFixed, "FormatBoldFixed"),
        (
            "Helvetica-Oblique",
            FormatBlock::ItalicFixed,
            "FormatItalicFixed",
        ),
    ];
    for (face, block, name) in cases {
        let mut file = lopdf::Document::load_mem(&pdfs::content_document_with(&content)).unwrap();
        let page = file.get_pages()[&1];
        let font = |name: &str| {
            dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name }
        };
        // The only font there is to write "Heavy" in.
        let fonts = dictionary! { "F1" => font("Times-Roman"), "F2" => font(face) };
        let page = file.get_dictionary_mut(page).unwrap();
        let resources = page.get_mut(b"Resources").unwrap().as_dict_mut().unwrap();
        resources.set("Font", fonts);
        let mut bytes = Vec::new();
        file.save_to(&mut bytes).unwrap();
        let mut model = open(&bytes);
        let format = copy(&model, &["Source"]);
        let why = refused(&mut model, "Heavy", &format).kind;
        assert_eq!(why, ErrorKind::FormatRefused(block));
        assert_eq!(why.name(), name);
    }
}

#[test]
fn what_is_asked_wrongly_is_refused() {
    let mut model = page();
    let format = copy(&model, &["Source"]);
    let target = members(&model, 0, &["Target words"]);
    let square = ContentMembers {
        paths: vec![model.read_page_content(0).unwrap().paths[0].id],
        ..ContentMembers::default()
    };
    let gone = ContentMembers {
        runs: vec![999],
        ..ContentMembers::default()
    };
    let kind = |given: Result<FormatGiven, EngineError>| given.expect_err("refused").kind;
    let far = model.give_text_format(7, &target, &format);
    assert_eq!(kind(far), ErrorKind::PageIndexOutOfBounds);
    for asked in [square, gone, ContentMembers::default()] {
        let given = model.give_text_format(0, &asked, &format);
        assert_eq!(kind(given), ErrorKind::UnsupportedOperation);
    }
    for runs in [&[][..], &[999]] {
        let copied = model.copy_text_format(0, runs).expect_err("refused");
        assert_eq!(copied.kind, ErrorKind::UnsupportedOperation);
    }
    assert!(!model.can_undo());

    let user = OpenCredentials::Password(pdfs::USER_PASSWORD.into());
    let mut locked = DocumentModel::open(&pdfs::unmodifiable_document(), &user).unwrap();
    let target = members(&locked, 0, &["Hello Vitela"]);
    locked
        .copy_text_format(0, &target.runs)
        .expect("only reads, and reading is allowed");
    let given = locked.give_text_format(0, &target, &format);
    assert_eq!(kind(given), ErrorKind::EditNotPermitted);
}
