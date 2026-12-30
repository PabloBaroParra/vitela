//! The list of fonts (#1072), through its widget.

use lopdf::dictionary;
use pdf_document::FontFamily::{Courier, Helvetica, TimesRoman};
use pdf_document::PageId;

use super::*;
use crate::app::content_edit::style_toggles::{toggle, Style};
use crate::app::content_edit::tracked::testing::{record, shown};
use crate::app::content_edit::{multi, text};
use crate::app::state::EditorField;

const LONG: &str = "Quite-The-Longest-Name-A-Font-Of-Any-File-Could-Ever-Come-To-Have";
const NAMED: (f64, f64) = (110.0, 604.0);
const CODED: (f64, f64) = (302.0, 604.0);

/// [`PAGE`] with a word in a font of a long name, and one in a font that does
/// not say which letters it has.
fn fonts_page() -> Fixture {
    let mut content = PAGE.to_vec();
    content.extend_from_slice(
        b" BT /F2 12 Tf 100 600 Td (Named) Tj ET BT /F0 12 Tf 300 600 Td <00010002> Tj ET",
    );
    let mut base = document_of(&content);
    let object = base.get_pages()[&1];
    let part = dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Kai", "DW" => 500,
    };
    let simple = |name: &str| {
        dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name,
            "Encoding" => "WinAnsiEncoding",
        }
    };
    let fonts = dictionary! {
        "F1" => simple("Helvetica"),
        "F2" => simple(&format!("ABCDEF+{LONG}")),
        "F0" => dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Kai",
            "Encoding" => "Identity-H", "DescendantFonts" => vec![part.into()],
        },
    };
    let page = base.get_dictionary_mut(object).expect("a page");
    page.set("Resources", dictionary! { "Font" => fonts });
    let fixture = Fixture::opened_document(base, PageRotation::None);
    hold_refresh(fixture.viewer());
    fixture
}

/// What a choice in the open list does.
pub(super) fn pick_family(viewer: &Viewer, family: FontFamily) {
    let rows = rows(viewer);
    let at = FontFamily::ALL.iter().position(|of| *of == family);
    let at = at.expect("one of them") as u32;
    rows.font.set_selected(rows.own_font_count() + at);
}

fn listed(viewer: &Viewer) -> Vec<String> {
    let fonts = &rows(viewer).fonts;
    let names = (0..fonts.n_items()).filter_map(|at| fonts.string(at));
    names.map(String::from).collect()
}

/// The font each of `texts` is in in the saved file, and whether it is bold:
/// that is drawn where the page has no bold face of it.
fn saved_in<const N: usize>(viewer: &Viewer, texts: [&str; N]) -> [String; N] {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let file = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let page = file.get_pages()[&1];
    let content = pdf_edit::read_page_content(&file, PageId(0)).expect("the page reads");
    texts.map(|text| {
        let run = content.text_runs.iter().find(|run| run.text == text);
        let run = run.expect("the text is in the file");
        let style = pdf_edit::text_run_style(&file, page, run).expect("a style");
        let look = pdf_edit::text_run_look(&file, page, run).expect("a look");
        let bold = if look.look.bold { ", bold" } else { "" };
        style.base_font + bold
    })
}

/// The fonts and the size the editor opens the selected text in.
fn opened_in(viewer: &Viewer) -> (Vec<String>, f64) {
    block::retype_selected(viewer);
    let look = with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("an editor");
        let look = &editor.camouflage.as_ref().expect("camouflaged").look;
        (look.font.families.clone(), look.size_pt)
    });
    editor::cancel(viewer);
    look
}

#[gtk::test]
fn gtk_ui_a_font_is_one_step_and_the_text_stays_selected() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    let three = ["Helvetica", "Times Roman", "Courier"];
    assert_eq!(listed(viewer), three, "its own is one of them");
    pick_family(viewer, Courier);
    pick_family(viewer, Courier);
    assert_eq!(steps(viewer), 1, "{}", viewer.last_said());
    assert_eq!(said(viewer)[..3], ["Courier", "20", "#0000FF"]);
    land_refresh(viewer);
    assert_eq!(
        (said(viewer)[0].as_str(), held_runs(viewer)),
        ("Courier", 1)
    );
    let texts = ["Blue", "the third"];
    assert_eq!(saved_in(viewer, texts), ["Courier", "Helvetica"]);
    for (forth, font) in [(false, "Helvetica"), (true, "Courier")] {
        (if forth { redo } else { undo })(viewer);
        choose(&fixture, WORD);
        assert_eq!(said(viewer)[0], font);
        assert_eq!(saved_in(viewer, ["Blue"]), [font]);
    }

    // Another font comes first, for as long as the text is in it.
    choose(&fixture, NAMED);
    assert_eq!(listed(viewer), [LONG, three[0], three[1], three[2]]);
    assert_eq!(said(viewer)[0], LONG);
    pick_family(viewer, Helvetica);
    assert_eq!((steps(viewer), said(viewer)[0].as_str()), (2, "Helvetica"));
    assert_eq!(listed(viewer), three);
    assert_eq!(saved_in(viewer, ["Named"]), ["Helvetica"]);
}

#[gtk::test]
fn gtk_ui_texts_in_several_fonts_are_given_one_as_bold_as_they_were() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    toggle(viewer, Style::Bold);
    land_refresh(viewer);
    pick(&fixture, &[PARAGRAPH, WORD, NAMED]);
    update_content_edit_controls(viewer);
    assert_eq!(said(viewer)[0], "Mixed");
    assert_eq!(listed(viewer).len(), 4);
    pick_family(viewer, TimesRoman);
    assert_eq!(steps(viewer), 2, "{}", viewer.last_said());
    assert_eq!(said(viewer)[0], "Times Roman", "bold or not");
    assert_eq!(held_runs(viewer), 5);
    let texts = ["the third", "Named", "Blue"];
    let faces = ["Times-Roman", "Times-Roman", "Times-Roman, bold"];
    assert_eq!(saved_in(viewer, texts), faces);
}

#[gtk::test]
fn gtk_ui_letters_a_font_lacks_leave_the_text_and_the_list_as_they_were() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    for (points, font) in [(&[CODED][..], "Kai"), (&[CODED, WORD], "Mixed")] {
        pick(&fixture, points);
        update_content_edit_controls(viewer);
        assert_eq!(said(viewer)[0], font);
        viewer.info("");
        pick_family(viewer, Courier);
        assert_eq!(viewer.last_said(), tr("edit-text-look-letters-missing"));
        assert_eq!((steps(viewer), said(viewer)[0].as_str()), (0, font));
        assert_eq!(held_runs(viewer), points.len());
    }
}

#[gtk::test]
fn gtk_ui_showing_a_font_is_no_choice_of_one() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    pick_family(viewer, Courier);
    land_refresh(viewer);
    let courier = (WORD, "Courier");
    for (point, font) in [(NAMED, LONG), courier, (PARAGRAPH, "Helvetica"), courier] {
        choose(&fixture, point);
        assert_eq!((steps(viewer), said(viewer)[0].as_str()), (1, font));
    }
    // Chosen for one text, it does not land on the next.
    let run = run(viewer, "Named");
    with_session(viewer, |session| {
        let held = session.selected_text_block.as_mut().expect("a block");
        (held.run, held.block) = (run, Vec::new());
    });
    pick_family(viewer, TimesRoman);
    assert_eq!((steps(viewer), said(viewer)[0].as_str()), (1, "Courier"));
}

#[gtk::test]
fn gtk_ui_text_in_another_font_can_still_be_edited() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    choose(&fixture, NAMED);
    pick_family(viewer, Courier);
    let item = run(viewer, "Blue");
    let to = pdf_document::Rect {
        y: 300.0,
        ..item.bbox
    };
    record(viewer, Command::MoveTextRun { item, to });
    choose(&fixture, NAMED);
    assert_eq!(said(viewer)[..3], ["Courier", "12", "#000000"]);
    let courier = ["Courier", "monospace"].map(String::from).to_vec();
    assert_eq!(opened_in(viewer), (courier, 12.0));
    choose(&fixture, NAMED);
    toggle(viewer, Style::Bold);
    land_refresh(viewer);
    assert_eq!(said(viewer)[0], "Courier");
    assert_eq!(saved_in(viewer, ["Named"]), ["Courier, bold"]);
    undo(viewer);
    assert_eq!(saved_in(viewer, ["Named"]), ["Courier"]);
    redo(viewer);

    choose(&fixture, NAMED);
    block::retype_selected(viewer);
    let field = with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("an editor");
        editor.field.clone()
    });
    let crate::app::state::EditorField::Line(entry) = field else {
        panic!("one line opens an entry");
    };
    entry.set_text("Renamed");
    editor::commit(viewer);
    assert_eq!(saved_in(viewer, ["Renamed"]), ["Courier, bold"]);
}

/// Two texts of the file in one embedded font, one of them given another: the
/// editor opens each in its own, whichever was opened first.
#[gtk::test]
fn gtk_ui_the_editor_opens_each_text_in_the_font_it_has_now() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
    for opened_before in [true, false] {
        let base = lopdf::Document::load(&path).expect("committed fixture loads");
        let fixture = Fixture::opened_document(base, PageRotation::None);
        let viewer = fixture.viewer();
        hold_refresh(viewer);
        let runs = shown(viewer).text_runs;
        let changed = runs[0].text.clone();
        let is_like_it = |run: &&TextRun| run.resource_font_name == runs[0].resource_font_name;
        let other = runs.iter().skip(1).find(is_like_it).expect("one like it");
        let families = |text: &str| {
            select_line(viewer, text);
            opened_in(viewer).0
        };
        let own = opened_before.then(|| families(&changed));
        select_line(viewer, &changed);
        pick_family(viewer, Courier);
        assert_eq!(steps(viewer), 1, "{}", viewer.last_said());
        assert_eq!(families(&changed), ["Courier", "monospace"]);
        let untouched = families(&other.text);
        assert_ne!(untouched, ["Courier", "monospace"]);
        assert_eq!(
            untouched.len() == 1,
            crate::app::content_edit::camouflage::can_register()
        );
        assert!(own.is_none_or(|own| own == untouched));
    }
}

#[gtk::test]
fn gtk_ui_the_list_is_greyed_with_the_other_rows() {
    let fixture = fonts_page();
    let viewer = fixture.viewer();
    let greyed = |reason: &str| {
        let font = &rows(viewer).font;
        assert!(!font.is_sensitive(), "{reason}");
        assert!(font.tooltip_text().is_some_and(|tip| tip.contains(reason)));
        // One that is chosen all the same is refused.
        pick_family(viewer, Courier);
        assert_eq!((steps(viewer), said(viewer)[0].as_str()), (0, "Helvetica"));
    };
    choose(&fixture, GHOST);
    greyed(&tr("edit-text-look-invisible"));
    choose(&fixture, WORD);
    assert!(rows(viewer).font.is_sensitive());
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    greyed(&tr(locks::LOCKED));
    toggle_lock(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = crate::app::state::ContentEditAccess::Forbidden;
    });
    refresh(viewer);
    greyed(&viewer.content_edit_refusal().expect("a reason"));
}

#[gtk::test]
fn gtk_ui_the_list_is_named_fits_the_panel_and_keeps_the_focus() {
    for (language, name) in [
        (Language::English, "Font of the selected text: "),
        (Language::Spanish, "Fuente del texto seleccionado: "),
    ] {
        let _language = speak(language);
        let fixture = fonts_page();
        let viewer = fixture.viewer();
        crate::app::content_edit::open_edit_pdf(viewer);
        let width = || {
            pump_for(std::time::Duration::from_millis(50));
            let card = viewer.edit_panel.text_hint.parent().expect("the card");
            card.measure(Orientation::Horizontal, -1).0
        };
        let before = width();
        choose(&fixture, NAMED);
        assert!(width() <= before, "{language:?}: {} > {before}", width());
        let font = &rows(viewer).font;
        let named = format!("{name}{LONG}");
        assert_eq!(accessible_label_mismatch(font, &named), None);
        assert_eq!(font.tooltip_text().as_deref(), Some(named.as_str()));

        assert!(font.grab_focus());
        pick_family(viewer, Courier);
        land_refresh(viewer);
        assert!(rows(viewer).has_cursor(), "kept over the refresh");
        assert_eq!(
            accessible_label_mismatch(font, &format!("{name}Courier")),
            None
        );
    }
}

fn move_selected(viewer: &Viewer) {
    let block = with_session(viewer, |session| {
        let held = session.selected_text_block.as_ref()?;
        Some((held.run.clone(), held.block.clone()))
    });
    let Some((run, block)) = block else {
        return multi::commit_move(viewer, 0, 5.0, -9.0);
    };
    let to = pdf_document::Rect {
        x: run.bbox.x + 5.0,
        y: run.bbox.y - 9.0,
        ..run.bbox
    };
    text::commit_move(viewer, 0, run, block, to);
}

/// Types over the selected text as the editor has it.
fn retype(viewer: &Viewer) {
    if !block::retype_selected(viewer) {
        return;
    }
    // Let go of before it is typed in: the field tells the window at once.
    let (line, paragraph) = with_session(viewer, |session| {
        match &session.content_editor.as_ref().expect("an editor").field {
            EditorField::Line(entry) => (Some(entry.clone()), None),
            EditorField::Paragraph { view, .. } => (None, Some(view.buffer())),
        }
    });
    line.inspect(|entry| entry.set_text("Other"));
    paragraph.inspect(|text| text.set_text("Other"));
    editor::commit(viewer);
}

/// An edit after a change of the font has the queue written first, which gives
/// everything other ids. What was selected still is, wherever it is after the
/// same edit of text that kept its font.
#[gtk::test]
fn gtk_ui_edits_after_a_font_keep_the_text_selected() {
    type Edit = fn(&Viewer);
    let edits: [(&str, Edit); 10] = [
        ("bold", |viewer| toggle(viewer, Style::Bold)),
        ("italic", |viewer| toggle(viewer, Style::Italic)),
        ("underline", |viewer| toggle(viewer, Style::Underline)),
        ("another font", |viewer| pick_family(viewer, Courier)),
        ("a size", |viewer| type_size(viewer, "14")),
        ("letters", |viewer| {
            rows(viewer).letters.set_text("1");
            rows(viewer).letters.emit_activate();
        }),
        ("a colour", |viewer| color(viewer, RED)),
        ("an edge", |viewer| press(viewer, Alignment::Right)),
        ("a move", move_selected),
        ("a retype", retype),
    ];
    let subset = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_embedded_subset.pdf");
    let selections: [&[(f64, f64)]; 4] = [&[WORD], &[PARAGRAPH], &[WORD, PARAGRAPH], &[]];
    let mut wrong = Vec::new();
    for (name, edit) in edits {
        for points in selections {
            // An editor loads the font the file embeds for the whole process,
            // and another test opens one with a font of that name.
            if name == "a retype" && points.is_empty() {
                continue;
            }
            let selected_after = |family: bool| {
                let fixture = if points.is_empty() {
                    let base = lopdf::Document::load(&subset).expect("the fixture loads");
                    Fixture::opened_document(base, PageRotation::None)
                } else {
                    page()
                };
                let viewer = fixture.viewer();
                hold_refresh(viewer);
                match points {
                    [] => select_line(viewer, &shown(viewer).text_runs[0].text),
                    [one] => choose(&fixture, *one),
                    several => pick(&fixture, several),
                }
                update_content_edit_controls(viewer);
                if family {
                    pick_family(viewer, TimesRoman);
                    land_refresh(viewer);
                    assert_eq!(said(viewer)[0], "Times Roman", "{}", viewer.last_said());
                }
                let before = with_session(viewer, |session| session.edit_revision);
                edit(viewer);
                let edited = with_session(viewer, |session| session.edit_revision) > before;
                land_refresh(viewer);
                let texts = with_session(viewer, |session| {
                    let runs = target(session).map_or(Vec::new(), |held| held.runs);
                    let mut texts: Vec<_> = runs.into_iter().map(|run| run.text).collect();
                    texts.sort();
                    texts
                });
                assert_eq!(rows(viewer).root.get_visible(), !texts.is_empty());
                (edited, texts)
            };
            let kept = selected_after(false);
            let after = selected_after(true);
            if after != kept {
                wrong.push(format!("{name} of {points:?}: {after:?}, not {kept:?}"));
            }
            // One line alone has no edge to be put at, and a retype always
            // lets go of its text.
            let holds = !kept.0 || !kept.1.is_empty() || name == "a retype";
            assert!(holds, "{name} of {points:?}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
