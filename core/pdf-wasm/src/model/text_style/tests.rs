use super::*;
use crate::model::{pdfs, SelectionEdit, TextBlockEdit, TextRunEdit};
use pdf_edit::TextStyleRefusal;
use pdf_manip::OpenCredentials;

mod letters;
mod paragraph;

const RED: [u8; 3] = [220, 40, 40];

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn ids(model: &DocumentModel, texts: &[&str]) -> Vec<u64> {
    let runs = model.read_page_content(0).expect("reads").runs;
    (texts.iter())
        .map(|text| {
            let found = runs.iter().find(|run| run.text == *text);
            found
                .unwrap_or_else(|| panic!("no {text:?} in {runs:?}"))
                .id
        })
        .collect()
}

fn only_runs(runs: Vec<u64>) -> ContentMembers {
    ContentMembers {
        runs,
        ..ContentMembers::default()
    }
}

fn sized(size: f64) -> TextStyleChange {
    TextStyleChange {
        size: Some(size),
        ..TextStyleChange::default()
    }
}

fn coloured(fill: [u8; 3]) -> TextStyleChange {
    TextStyleChange {
        fill: Some(fill),
        ..TextStyleChange::default()
    }
}

/// Changes the runs that say `texts`, and gives back their ids after it.
fn change(model: &mut DocumentModel, texts: &[&str], change: TextStyleChange) -> Vec<u64> {
    let members = only_runs(ids(model, texts));
    let now = model.set_text_style(0, &members, change);
    now.expect("changes").expect("all still there").runs
}

/// The size, to two decimals, and the colour of the run that says `text`.
fn look(model: &DocumentModel, text: &str) -> (f64, [u8; 3]) {
    let offer = model.text_offer(0, &ids(model, &[text])).expect("reads");
    let style = offer.expect("the page can say").runs.remove(0).style;
    (
        (style.font_size * 100.0).round() / 100.0,
        style
            .fill_rgb
            .map(|channel| (channel * 255.0).round() as u8),
    )
}

fn texts_of(model: &DocumentModel, ids: &[u64]) -> Vec<String> {
    let runs = model.read_page_content(0).expect("reads").runs;
    (ids.iter())
        .map(|id| runs.iter().find(|run| run.id == *id).unwrap().text.clone())
        .collect()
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
fn a_size_and_a_colour_are_one_step_each_and_the_save_writes_them() {
    let mut model = open(&pdfs::content_document());
    assert_eq!(look(&model, "Hello"), (12.0, [0, 0, 0]));

    let now = change(&mut model, &["Hello"], sized(18.0));
    assert_eq!(texts_of(&model, &now), ["Hello"]);
    assert_eq!(look(&model, "Hello"), (18.0, [0, 0, 0]));
    assert_eq!(look(&model, " world").0, 12.0, "the rest keeps its own");

    let now = change(&mut model, &["Hello"], coloured(RED));
    assert_eq!(texts_of(&model, &now), ["Hello"]);
    assert_eq!(look(&model, "Hello"), (18.0, RED));
    assert_eq!(steps(&mut model), 2);
    assert_eq!(look(&reopened(&model), "Hello"), (18.0, RED));

    assert!(model.undo());
    assert_eq!(look(&model, "Hello"), (18.0, [0, 0, 0]));
    assert!(model.undo());
    assert_eq!(look(&model, "Hello"), (12.0, [0, 0, 0]));
}

#[test]
fn a_change_asks_for_the_pages_to_be_drawn_again() {
    let mut model = open(&pdfs::content_document());
    let before = model.paint_revision();
    change(&mut model, &["Hello"], coloured(RED));
    assert!(model.preview_stale());
    assert_ne!(model.paint_revision(), before);
}

#[test]
fn both_at_once_are_one_step() {
    let mut model = open(&pdfs::content_document());
    let both = TextStyleChange {
        size: Some(20.0),
        fill: Some(RED),
        ..TextStyleChange::default()
    };
    change(&mut model, &["Hello"], both);
    assert_eq!(steps(&mut model), 1);
    assert_eq!(look(&model, "Hello"), (20.0, RED));
}

#[test]
fn a_paragraph_grows_as_one_text_and_its_runs_come_back_in_the_order_asked() {
    let mut model = open(&pdfs::content_document());
    let lines = ["Second line", "First line"];
    let now = change(&mut model, &lines, sized(24.0));
    assert_eq!(texts_of(&model, &now), lines);
    assert_eq!(steps(&mut model), 1);
    let block = model.read_paragraph_blocks(0).unwrap().into_iter();
    let block = { block }.find(|block| block.text.starts_with("First"));
    let block = block.expect("still a paragraph");
    assert_eq!(block.text, "First line\nSecond line");
    assert_eq!(block.leading, Some(28.0), "it grows with the letters");
}

#[test]
fn several_texts_take_the_value_whatever_each_had() {
    let mut model = open(&pdfs::content_document());
    change(&mut model, &["Hello"], sized(30.0));
    let all = ["Hello", "First line", "Second line"];
    change(&mut model, &all, sized(10.0));
    assert!(all.iter().all(|text| look(&model, text).0 == 10.0));
}

#[test]
fn a_word_grown_over_another_is_still_the_one_that_was_asked_about() {
    let mut model = open(&pdfs::content_document_with(
        b"BT /F1 12 Tf 72 700 Td (same) Tj ET BT /F1 12 Tf 72 680 Td (same) Tj ET",
    ));
    let runs = model.read_page_content(0).unwrap().runs;
    let lower = runs
        .iter()
        .min_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y))
        .unwrap();
    let asked = only_runs(vec![lower.id]);
    let now = model.set_text_style(0, &asked, sized(60.0)).unwrap();
    let now = now.expect("told apart").runs;
    let runs = model.read_page_content(0).unwrap().runs;
    let after = runs.iter().find(|run| run.id == now[0]).unwrap();
    assert!(after.bbox.height > 40.0, "the one that grew: {after:?}");
}

#[test]
fn text_with_an_unsaved_edit_changes_too() {
    let mut model = open(&pdfs::content_document());
    let run = ids(&model, &["Hello"])[0];
    let text = "Howdy".to_string();
    let retype = TextRunEdit::Retype { page: 0, run, text };
    model.apply_text_run_edit(retype).unwrap();
    let run = ids(&model, &["Howdy"])[0];
    let (dx, dy) = (30.0, 20.0);
    let shift = TextRunEdit::Move {
        page: 0,
        run,
        dx,
        dy,
    };
    model.apply_text_run_edit(shift).unwrap();
    let now = change(&mut model, &["Howdy"], sized(16.0));
    assert_eq!(texts_of(&model, &now), ["Howdy"]);
    assert_eq!(look(&reopened(&model), "Howdy").0, 16.0);

    let insert = TextBlockEdit::Insert {
        page: 0,
        at: (300.0, 200.0),
        text: "New".into(),
        size: 14.0,
    };
    model.apply_text_block_edit(insert).unwrap();
    assert_eq!(look(&model, "New").0, 14.0, "it is in no file yet");
    let now = change(&mut model, &["New"], coloured(RED));
    assert_eq!(texts_of(&model, &now), ["New"]);
    assert_eq!(look(&reopened(&model), "New"), (14.0, RED));
}

#[test]
fn a_pasted_copy_changes_and_leaves_the_original_alone() {
    let mut model = open(&pdfs::content_document());
    let asked = only_runs(ids(&model, &["First line", "Second line"]));
    let clip = model.copy_content_selection(0, &asked, false).unwrap();
    model.paste_content(0, clip, (300.0, 640.0)).unwrap();
    let pasted: Vec<u64> = (model.read_page_content(0).unwrap().runs.iter())
        .filter(|run| run.pending)
        .map(|run| run.id)
        .collect();
    assert_eq!(pasted.len(), 2);
    let base = model.content_base_generation();
    let now = model.set_text_style(0, &only_runs(pasted), sized(9.0));
    let now = now.expect("changes").expect("told apart").runs;
    assert_ne!(model.content_base_generation(), base, "by other names now");
    let runs = model.read_page_content(0).unwrap().runs;
    for run in runs.iter().filter(|run| run.text.ends_with("line")) {
        let offer = model.text_offer(0, &[run.id]).unwrap().unwrap();
        let size = if now.contains(&run.id) { 9.0 } else { 12.0 };
        assert!(
            (offer.runs[0].style.font_size - size).abs() < 1e-6,
            "{run:?}"
        );
    }
}

#[test]
fn what_is_selected_with_the_text_is_told_again_too() {
    let mut model = open(&pdfs::content_document());
    let content = model.read_page_content(0).unwrap();
    let members = ContentMembers {
        runs: ids(&model, &["Hello"]),
        images: vec![content.images[0].id],
        paths: vec![content.paths[1].id],
    };
    let now = model.set_text_style(0, &members, sized(18.0)).unwrap();
    let now = now.expect("all told");
    let after = model.read_page_content(0).unwrap();
    let image = after.images.iter().find(|image| image.id == now.images[0]);
    let path = after.paths.iter().find(|path| path.id == now.paths[0]);
    assert_eq!(image.unwrap().bbox, content.images[0].bbox);
    assert_eq!(path.unwrap().bbox, content.paths[1].bbox);
    // And they can be moved as they are named.
    let shift = SelectionEdit::Move {
        page: 0,
        members: now,
        dx: 5.0,
        dy: 5.0,
    };
    model.apply_selection_edit(shift).expect("moves");
}

#[test]
fn an_underline_goes_with_its_text() {
    let mut model = open(&pdfs::content_document());
    let look = pdf_document::TextRunLook {
        underline: true,
        ..Default::default()
    };
    let runs = ids(&model, &["Hello"]);
    let restyle = TextRunEdit::Restyle {
        page: 0,
        runs,
        look,
    };
    model.apply_text_run_edit(restyle).unwrap();
    let now = change(&mut model, &["Hello"], sized(18.0));
    let look = model.text_run_look(0, now[0]).unwrap().unwrap().look;
    assert!(look.underline);
}

#[test]
fn text_that_cannot_change_says_why_and_stays() {
    let mut model = open(&pdfs::content_document_with(
        b"BT /F1 12 Tf 3 Tr 72 700 Td (Hidden) Tj ET BT 0 Tr 72 600 Td (Shown) Tj ET",
    ));
    let runs = ids(&model, &["Hidden"]);
    let offer = model.text_offer(0, &runs).unwrap().unwrap();
    assert_eq!(offer.runs[0].size, Err(TextStyleRefusal::Invisible));
    assert_eq!(offer.runs[0].fill, Err(TextStyleRefusal::Invisible));
    let refused = model.set_text_style(0, &only_runs(runs), sized(20.0));
    let refused = refused.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::UnsupportedOperation);
    assert!(refused.message.contains("invisible"), "{refused}");
    assert!(!model.can_undo());

    let shown = only_runs(ids(&model, &["Shown"]));
    for size in [0.5, 1000.5, f64::NAN] {
        assert!(model.set_text_style(0, &shown, sized(size)).is_err());
    }
    assert!(!model.can_undo());
}

#[test]
fn what_is_asked_wrongly_is_refused_and_nothing_asked_records_nothing() {
    let mut model = open(&pdfs::content_document());
    let hello = only_runs(ids(&model, &["Hello"]));
    let kind =
        |refused: Result<Option<ContentMembers>, EngineError>| refused.expect_err("refused").kind;
    assert_eq!(
        model.set_text_style(0, &hello, TextStyleChange::default()),
        Ok(Some(hello.clone()))
    );
    assert!(!model.can_undo());
    assert_eq!(
        kind(model.set_text_style(7, &hello, sized(9.0))),
        ErrorKind::PageIndexOutOfBounds
    );
    for members in [only_runs(vec![999]), ContentMembers::default()] {
        assert_eq!(
            kind(model.set_text_style(0, &members, sized(9.0))),
            ErrorKind::UnsupportedOperation
        );
    }
    let image = model.read_page_content(0).unwrap().images[0].id;
    let no_text = ContentMembers {
        images: vec![image],
        ..ContentMembers::default()
    };
    assert_eq!(
        kind(model.set_text_style(0, &no_text, sized(9.0))),
        ErrorKind::UnsupportedOperation
    );
    assert!(model.text_offer(0, &[]).is_err());
    assert!(model.text_offer(0, &[999]).is_err());
}

#[test]
fn a_document_that_forbids_it_refuses_the_change_and_still_says_the_look() {
    let password = OpenCredentials::Password(pdfs::USER_PASSWORD.into());
    let mut model = DocumentModel::open(&pdfs::unmodifiable_document(), &password).expect("opens");
    let runs = vec![model.read_page_content(0).unwrap().runs[0].id];
    assert!(model.text_offer(0, &runs).unwrap().is_some());
    let refused = model.set_text_style(0, &only_runs(runs), sized(9.0));
    assert_eq!(refused.unwrap_err().kind, ErrorKind::EditNotPermitted);
}
