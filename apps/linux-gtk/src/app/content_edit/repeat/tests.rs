//! Repeating a selection on other pages, from the menu entry to what each
//! page shows.

use gtk::prelude::*;
use gtk::{CheckButton, Entry, Label};
use lopdf::Object;
use pdf_document::{Command, Orientation, Page, PageId, PageSize, Rotation};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use super::{begin, refusal};
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{
    click, document_of, entries, force_checkpoint, generation, group, held, items, open, record,
    redo, save_and_wait, settle, shift_click, step, undo, with_session, ALPHA, BLUE, GREEN, PAGE,
    RED,
};
use crate::app::context_menu::{take_opened, Opened};
use crate::app::dialog::test_support::{button_labelled, dialog_titled, is_open};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{ContentEditAccess, ContentSelection, TextAccess, Viewer};
use crate::app::test_support::wait_until;

/// The content of every page but the first.
const OTHER: &[u8] = b"0.5 g 300 50 20 20 re f";

/// `PAGE`, then `others` more pages; `shape` sees each of those before the
/// file is written, by its page number.
fn file_of(others: usize, shape: impl Fn(usize, &mut lopdf::Dictionary)) -> lopdf::Document {
    let mut base = document_of(PAGE);
    let first = base.get_pages()[&1];
    let parent = base.get_dictionary(first).unwrap().get(b"Parent").unwrap();
    let parent = parent.as_reference().unwrap();
    let mut kids = vec![Object::Reference(first)];
    for number in 2..others + 2 {
        let mut page = base.get_dictionary(first).unwrap().clone();
        let content = lopdf::Stream::new(lopdf::Dictionary::new(), OTHER.to_vec());
        page.set("Contents", base.add_object(content));
        shape(number, &mut page);
        kids.push(Object::Reference(base.add_object(page)));
    }
    let tree = base.get_dictionary_mut(parent).unwrap();
    tree.set("Count", kids.len() as i64);
    tree.set("Kids", kids);
    base
}

/// A document of `total` pages open on the first, no refresh reopening it.
fn document(total: usize) -> Fixture {
    opened(file_of(total - 1, |_, _| {}))
}

fn opened(base: lopdf::Document) -> Fixture {
    let fixture = Fixture::opened_document(base, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    fixture
}

/// The dialog over the current selection, driven by what it reads.
struct Asked(gtk::Window);

/// The cases share one main thread, and look a dialog up by its title: none
/// may be left standing for the next.
impl Drop for Asked {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

impl Asked {
    fn over(viewer: &Viewer) -> Self {
        begin(viewer);
        Self::up()
    }

    fn up() -> Self {
        Self(dialog_titled(&tr("edit-repeat-title")))
    }

    fn widgets<T: IsA<gtk::Widget>>(&self) -> Vec<T> {
        fn collect<T: IsA<gtk::Widget>>(widget: &gtk::Widget, found: &mut Vec<T>) {
            if let Some(widget) = widget.downcast_ref::<T>() {
                found.push(widget.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                collect(&current, found);
                child = current.next_sibling();
            }
        }
        let mut found = Vec::new();
        collect(self.0.upcast_ref(), &mut found);
        found
    }

    fn choose(&self, key: &str) -> &Self {
        let label = tr(key);
        let mut choices = self.widgets::<CheckButton>().into_iter();
        let choice = choices.find(|choice| choice.label().as_deref() == Some(label.as_str()));
        choice.expect("the choice").set_active(true);
        self
    }

    fn type_range(&self, range: &str) -> &Self {
        self.choose("edit-repeat-range");
        self.widgets::<Entry>()[0].set_text(range);
        self
    }

    /// The one line that says how the choice comes out.
    fn says(&self) -> String {
        let mut labels = self.widgets::<Label>().into_iter();
        let line = labels.find(|label| label.accessible_role() == gtk::AccessibleRole::Status);
        line.expect("the status line").text().to_string()
    }

    fn accepts(&self) -> bool {
        button_labelled(&self.0, &tr("edit-repeat-accept")).is_sensitive()
    }

    fn accept(&self) {
        assert!(self.accepts(), "{}", self.says());
        button_labelled(&self.0, &tr("edit-repeat-accept")).emit_clicked();
    }
}

/// The menu a secondary press at `at` opens.
fn menu_at(fixture: &Fixture, at: (f64, f64)) -> Opened {
    let viewer = fixture.viewer();
    take_opened();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let (x, y) = fixture.on_screen(at);
    let layer = layer.upcast_ref();
    assert!(crate::app::page_menu::open_at(viewer, layer, 0, x, y));
    take_opened().expect("a menu opens")
}

/// How many items each page shows.
fn counts(viewer: &Viewer, total: usize) -> Vec<usize> {
    let count = |index| crate::app::content_edit::multi::item_count(&items(viewer, index));
    (0..total).map(count).collect()
}

fn will_copy(count: usize) -> String {
    tr_args("edit-repeat-count", &[("count", count.into())])
}

fn said_done(count: usize) -> String {
    tr_args("edit-repeat-did", &[("count", count.into())])
}

/// The status line of the refresh an edit asked for, held back here.
fn pending_status(viewer: &Viewer) -> Option<String> {
    viewer.state.borrow().preview_refresh_pending.clone()
}

#[gtk::test]
fn gtk_ui_the_menu_offers_it_after_duplicate() {
    let fixture = document(3);
    let viewer = fixture.viewer();
    click(&fixture, RED);
    let menu = menu_at(&fixture, RED);
    let labels = menu.labels();
    let duplicate = labels
        .iter()
        .position(|l| *l == tr("annotate-menu-duplicate"));
    assert_eq!(labels[duplicate.unwrap() + 1], tr("edit-menu-repeat"));
    assert!(menu.is_enabled(&tr("edit-menu-repeat")));

    menu.choose(&tr("edit-menu-repeat"));
    let title = tr("edit-repeat-title");
    assert!(wait_until(|| is_open(&title)));
    assert_eq!(Asked::up().says(), will_copy(2));
    assert!(entries(viewer).is_empty(), "asking changes nothing");
}

#[gtk::test]
fn gtk_ui_the_entry_is_greyed_with_what_refuses_it() {
    let reason = |fixture: &Fixture| {
        click(fixture, RED);
        let menu = menu_at(fixture, RED);
        assert!(!menu.is_enabled(&tr("edit-menu-repeat")));
        menu.reason(&tr("edit-menu-repeat"))
    };
    let single = document(1);
    assert_eq!(reason(&single), Some(tr("edit-menu-repeat-needs")));
    drop(single);

    let fixture = document(2);
    let viewer = fixture.viewer();
    assert_eq!(refusal(viewer), None);
    with_session(viewer, |session| {
        session.text_access = TextAccess::Forbidden
    });
    assert_eq!(reason(&fixture), viewer.text_extraction_refusal());
    with_session(viewer, |session| {
        session.text_access = TextAccess::Allowed;
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    assert_eq!(reason(&fixture), viewer.content_edit_refusal());
    begin(viewer);
    assert!(!is_open(&tr("edit-repeat-title")));
}

#[gtk::test]
fn gtk_ui_the_dialog_counts_the_pages_as_they_are_chosen() {
    let fixture = document(5);
    click(&fixture, RED);
    let asked = Asked::over(fixture.viewer());
    assert_eq!(asked.says(), will_copy(4));
    // Page 1 is odd, and has the selection.
    assert_eq!(asked.choose("edit-repeat-odd").says(), will_copy(2));
    assert_eq!(asked.choose("edit-repeat-even").says(), will_copy(2));
    assert!(asked.accepts());

    asked.choose("edit-repeat-range");
    assert_eq!(asked.says(), tr("edit-repeat-range-empty"));
    assert!(!asked.accepts());
    assert_eq!(asked.type_range("1-2").says(), will_copy(1));
    assert!(asked.accepts());
    asked.type_range("1");
    assert_eq!(asked.says(), tr("edit-repeat-no-other"));
    assert!(!asked.accepts());
    asked.type_range("2-9");
    assert!(asked.says().contains('9') && !asked.accepts());
    assert_eq!(asked.choose("edit-repeat-all").says(), will_copy(4));
}

#[gtk::test]
fn gtk_ui_every_chosen_page_gets_a_copy_in_one_undo_step() {
    let fixture = document(5);
    let viewer = fixture.viewer();
    click(&fixture, RED);
    shift_click(&fixture, ALPHA);
    let original = held(viewer);
    let asked = Asked::over(viewer);
    asked.type_range("1,3-4").accept();
    assert!(!is_open(&tr("edit-repeat-title")));

    assert!(matches!(
        entries(viewer).as_slice(),
        [Command::RepeatContent { .. }]
    ));
    assert_eq!(counts(viewer, 5), [5, 1, 3, 3, 1]);
    assert_eq!(pending_status(viewer), Some(said_done(2)));
    let copies = items(viewer, 2);
    assert_eq!(copies.runs[0].text, "Alpha");
    assert_eq!(copies.runs[0].bbox, original.runs[0].bbox);
    assert_eq!(copies.paths[1].bbox, original.paths[0].bbox);
    // The original stays selected, and is not copied onto itself.
    settle(viewer);
    assert_eq!(held(viewer), original);
    assert!(with_session(viewer, |session| session.unsaved_to_disk));

    undo(viewer);
    assert_eq!(counts(viewer, 5), [5, 1, 1, 1, 1]);
    assert!(entries(viewer).is_empty());
    redo(viewer);
    assert_eq!(counts(viewer, 5), [5, 1, 3, 3, 1]);
}

/// Odd and even go by the number the app shows, after a page was moved.
#[gtk::test]
fn gtk_ui_odd_and_even_go_by_the_place_of_the_page() {
    let fixture = document(4);
    let viewer = fixture.viewer();
    with_session(viewer, |session| {
        let pages = &mut session.document_model.as_mut().unwrap().pages;
        // 0 1 2 3 becomes 0 3 1 2.
        let last = pages.remove(3);
        pages.insert(1, last);
    });
    click(&fixture, RED);
    Asked::over(viewer).choose("edit-repeat-even").accept();
    let [Command::RepeatContent { places, .. }] = &entries(viewer)[..] else {
        panic!("one step");
    };
    let pages: Vec<PageId> = places.iter().map(|(page, _)| *page).collect();
    assert_eq!(pages, [PageId(3), PageId(2)]);
}

/// A page that cannot take a copy is named by its number, the dialog stays
/// open on the choice, and nothing is recorded.
#[gtk::test]
fn gtk_ui_a_page_that_cannot_take_it_is_named_and_nothing_changes() {
    let fixture = opened(file_of(4, |number, page| match number {
        3 => page.set("MediaBox", vec![0.into(), 0.into(), 595.into(), 100.into()]),
        4 => page.set("Rotate", 90),
        _ => {}
    }));
    let viewer = fixture.viewer();
    with_session(viewer, |session| {
        let pages = &mut session.document_model.as_mut().unwrap().pages;
        pages.push(Page::blank(PageId(50), PageSize::A4, Orientation::Portrait));
        // As the file says it is.
        assert_eq!(pages[3].rotation, Rotation::Clockwise90);
    });
    click(&fixture, RED);
    let asked = Asked::over(viewer);
    let refused = |key: &str, page: usize| tr_args(key, &[("page", page.into())]);
    for (range, said) in [
        ("2-3", refused("edit-repeat-outside", 3)),
        ("2,4", refused("edit-repeat-turned", 4)),
        ("2,6", refused("edit-repeat-unsaved", 6)),
    ] {
        asked.type_range(range).accept();
        assert_eq!(asked.says(), said);
        assert!(is_open(&tr("edit-repeat-title")));
        assert!(entries(viewer).is_empty());
    }
    asked.type_range("2,5").accept();
    assert_eq!(counts(viewer, 5), [5, 2, 1, 1, 2]);
}

/// What was copied when the dialog opened is only good for the document as
/// it was then.
#[gtk::test]
fn gtk_ui_a_document_changed_meanwhile_is_left_alone() {
    let fixture = document(2);
    let viewer = fixture.viewer();
    click(&fixture, RED);
    let asked = Asked::over(viewer);
    with_session(viewer, |session| session.edit_revision += 1);
    asked.accept();
    assert_eq!(asked.says(), tr("edit-repeat-changed"));
    assert!(entries(viewer).is_empty());
}

/// A copy can be changed at once, alone: the checkpoint that takes writes
/// the rest.
#[gtk::test]
fn gtk_ui_a_copy_is_edited_without_a_save() {
    let fixture = document(3);
    let viewer = fixture.viewer();
    click(&fixture, RED);
    shift_click(&fixture, ALPHA);
    Asked::over(viewer).accept();
    let before = generation(viewer);

    let copy = items(viewer, 1).runs[0].clone();
    let doc = with_session(viewer, |session| session.document_model.clone().unwrap());
    assert_eq!(
        super::command::pending_text_command(&doc, &copy),
        super::command::PendingText::NeedsCheckpoint
    );
    record(
        viewer,
        Command::ReplaceTextRunContent {
            item: copy,
            after: "Gamma".to_string(),
        },
    );
    assert_eq!(generation(viewer), before + 1);
    assert_eq!(items(viewer, 1).runs[0].text, "Gamma");
    assert_eq!(items(viewer, 2).runs[0].text, "Alpha");
    assert_eq!(items(viewer, 0).runs[0].text, "Alpha");
}

fn groups_on(viewer: &Viewer, index: usize) -> Vec<Selection> {
    let shown = items(viewer, index);
    with_session(viewer, |session| {
        crate::app::content_edit::groups::partition(session, &shown)
    })
}

/// A group is a group on every page, each of its own, through a checkpoint
/// and back; a loose item beside it stays loose.
#[gtk::test]
fn gtk_ui_a_group_is_a_group_on_every_page() {
    let fixture = document(3);
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    shift_click(&fixture, GREEN);
    Asked::over(viewer).accept();
    let assert_grouped = |when: &str| {
        for page in [1, 2] {
            let groups = groups_on(viewer, page);
            assert_eq!(groups.len(), 1, "page {page} {when}");
            assert_eq!(groups[0].runs.len(), 1, "page {page} {when}");
            assert_eq!(groups[0].paths.len(), 1, "page {page} {when}");
        }
    };
    assert_grouped("right after");
    settle(viewer);
    force_checkpoint(&fixture);
    assert_grouped("after a checkpoint");
    // Nothing in the queue is on these pages this time.
    force_checkpoint(&fixture);
    assert_grouped("after a checkpoint of another page");
    undo(viewer);
    undo(viewer);
    assert_grouped("back over that one");
    // The retype, the line it was made from, and the repeat.
    undo(viewer);
    undo(viewer);
    assert_grouped("back before it");
    undo(viewer);
    assert!(groups_on(viewer, 1).is_empty());
    step(viewer, false);
    assert_grouped("redone");
}

/// A locked selection can be copied, and the copies are not locked.
#[gtk::test]
fn gtk_ui_copies_of_a_locked_item_are_not_locked() {
    let fixture = document(2);
    let viewer = fixture.viewer();
    click(&fixture, BLUE);
    crate::app::content_edit::locks::act::toggle(viewer);
    let menu = menu_at(&fixture, BLUE);
    assert!(menu.is_enabled(&tr("edit-menu-repeat")));
    Asked::over(viewer).accept();

    let copy = Selection {
        paths: vec![items(viewer, 1).paths[1].clone()],
        ..Selection::default()
    };
    let refusal = with_session(viewer, |session| {
        crate::app::content_edit::locks::refusal(session, &copy)
    });
    assert_eq!(refusal, None);
}

/// Over a real file: the refresh keeps the selection on the original, and
/// what the save writes opens again with every copy, and every group, there.
#[gtk::test]
fn gtk_ui_the_copies_and_the_selection_outlast_a_refresh_and_a_save() {
    let file = open("repeat", &mut file_of(2, |_, _| {}));
    let viewer = &file.built.viewer;
    let said = viewer.said_log();
    let all = items(viewer, 0);
    let members = Selection {
        runs: vec![all.runs[0].clone()],
        paths: vec![all.paths[0].clone()],
        ..Selection::default()
    };
    with_session(viewer, |session| {
        let keys = crate::app::content_edit::tracked::keys(&members);
        session.content_tracked.group(PageId(0), &keys);
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: members.clone(),
        });
    });
    Asked::over(viewer).accept();
    assert!(wait_until(|| said.borrow().contains(&said_done(2))));
    assert_eq!(held(viewer), members);
    assert_eq!(counts(viewer, 3), [5, 3, 3]);

    save_and_wait(&file);
    assert!(entries(viewer).is_empty(), "the queue was written");
    assert_eq!(counts(viewer, 3), [5, 3, 3]);
    for page in 0..3 {
        assert_eq!(groups_on(viewer, page).len(), 1, "page {page}");
        let run = items(viewer, page).runs[0].clone();
        assert_eq!(run.text, "Alpha");
        assert!(pdf_edit::pending_log_index(run.id).is_none());
    }
}

/// `PAGE` twice, its red square cyan on the second page: a copy of the first
/// page's things lands exactly on the second's own.
fn twin_pages() -> lopdf::Document {
    let mut base = file_of(1, |_, _| {});
    let own = String::from_utf8(PAGE.to_vec()).unwrap();
    let own = own.replace("1 0 0 rg", "0 1 1 rg").into_bytes();
    let own = base.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), own));
    let second = base.get_pages()[&2];
    let second = base.get_dictionary_mut(second).unwrap();
    second.set("Contents", own);
    base
}

/// The `nth` "Alpha" and the `nth` square on the second page, the page's own
/// before the copy.
fn alpha_and_square(viewer: &Viewer, nth: usize) -> Selection {
    let shown = items(viewer, 1);
    let square = |path: &&pdf_document::PathItem| path.bbox.width == 50.0;
    Selection {
        runs: vec![(shown.runs.iter())
            .filter(|run| run.text == "Alpha")
            .nth(nth)
            .expect("the line")
            .clone()],
        paths: vec![(shown.paths.iter().filter(square).nth(nth))
            .expect("the square")
            .clone()],
        ..Selection::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kept {
    Locked,
    Grouped,
}

impl Kept {
    /// On the second page's own line and square.
    fn put(self, viewer: &Viewer) {
        let keys = crate::app::content_edit::tracked::keys(&alpha_and_square(viewer, 0));
        with_session(viewer, |session| match self {
            Self::Locked => {
                let each: Vec<_> = keys.iter().map(|key| [*key].into()).collect();
                session.content_tracked.lock(PageId(1), &each);
            }
            Self::Grouped => session.content_tracked.group(PageId(1), &keys),
        });
    }

    /// The page's own line and square, which are painted first, are so kept
    /// where they always were, and no others are.
    fn assert_only_own(self, viewer: &Viewer, when: &str) {
        let shown = items(viewer, 1);
        let kept = match self {
            Self::Locked => with_session(viewer, |session| {
                let page = session.document_model.as_ref().unwrap().pages[1].id;
                let keys = crate::app::content_edit::locks::keys_on(session, page);
                crate::app::content_edit::tracked::subset(&shown, &keys)
            }),
            Self::Grouped => {
                let mut groups = groups_on(viewer, 1);
                assert_eq!(groups.len(), 1, "{self:?} {when}");
                groups.remove(0)
            }
        };
        assert_eq!(kept, alpha_and_square(viewer, 0), "{self:?} {when}");
        assert_eq!(kept.paths[0].bbox.y, 300.0, "{self:?} {when}");
    }
}

/// Lays the first page's line and square on the second, over its own.
fn lay_over(viewer: &Viewer) {
    let all = items(viewer, 0);
    let members = Selection {
        runs: vec![all.runs[0].clone()],
        paths: vec![all.paths[0].clone()],
        ..Selection::default()
    };
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    });
    Asked::over(viewer).accept();
}

/// A lock or a group stays on the page's own things when a copy laid exactly
/// over them is moved off, through the checkpoint that takes and back.
#[gtk::test]
fn gtk_ui_what_lies_under_a_copy_stays_locked_or_grouped() {
    for kept in [Kept::Locked, Kept::Grouped] {
        let fixture = opened(twin_pages());
        let viewer = fixture.viewer();
        kept.put(viewer);
        lay_over(viewer);
        kept.assert_only_own(viewer, "right after");
        let before = generation(viewer);
        let copy = alpha_and_square(viewer, 1);
        let up = pdf_edit::move_selection(&copy, 0.0, 60.0).unwrap();
        record(viewer, up);
        assert_eq!(generation(viewer), before + 1);
        kept.assert_only_own(viewer, "the copy moved");
        undo(viewer);
        kept.assert_only_own(viewer, "undone");
        redo(viewer);
        kept.assert_only_own(viewer, "redone");
        // And not only for the copy having left.
        undo(viewer);
        force_checkpoint(&fixture);
        kept.assert_only_own(viewer, "after a checkpoint with both there");
        undo(viewer);
        kept.assert_only_own(viewer, "back before it");
    }
}

/// The same over a real file, the copy moved first or still there when it is
/// saved. The page's own is the cyan one.
#[gtk::test]
fn gtk_ui_what_lies_under_a_copy_stays_locked_or_grouped_once_saved() {
    for kept in [Kept::Locked, Kept::Grouped] {
        for moved in [false, true] {
            let when = format!("saved, moved: {moved}");
            let file = open("repeat-under", &mut twin_pages());
            let viewer = &file.built.viewer;
            kept.put(viewer);
            lay_over(viewer);
            if moved {
                let copy = alpha_and_square(viewer, 1);
                record(viewer, pdf_edit::move_selection(&copy, 0.0, 60.0).unwrap());
            }
            save_and_wait(&file);
            assert!(entries(viewer).is_empty(), "the queue was written");
            kept.assert_only_own(viewer, &when);
            let page = with_session(viewer, |session| {
                let base = session.save_backing.as_ref().unwrap().base.clone();
                let page = base.as_lopdf().get_pages()[&2];
                base.as_lopdf().get_page_content(page)
            });
            // Of the two squares, it is the cyan one that never moved.
            let page = String::from_utf8_lossy(&page);
            assert!(page.contains("0 1 1 rg 100 300 50 50 re f"), "{page}");
        }
    }
}

/// A line moved is painted last once it is written. Of two equal ones at one
/// place the lock is on neither then, rather than on the wrong one; a lock on
/// anything else of the page stays.
#[gtk::test]
fn gtk_ui_a_lock_is_let_go_of_when_an_equal_line_was_moved_onto_it() {
    let equal = || {
        let mut base = twin_pages();
        let own = String::from_utf8(PAGE.to_vec()).unwrap();
        let page = base.get_pages()[&1];
        let own = own.replace("(Beta)", "(Alpha)").into_bytes();
        base.change_page_content(page, own).unwrap();
        base
    };
    let lock = |viewer: &Viewer, index: usize, item: Selection| {
        let red = Selection {
            paths: vec![items(viewer, index).paths[0].clone()],
            ..Selection::default()
        };
        with_session(viewer, |session| {
            let page = session.document_model.as_ref().unwrap().pages[index].id;
            let keys = [item, red].map(|item| crate::app::content_edit::tracked::keys(&item));
            session.content_tracked.lock(page, &keys);
        });
    };
    let locked = |viewer: &Viewer, index: usize| {
        let shown = items(viewer, index);
        with_session(viewer, |session| {
            let page = session.document_model.as_ref().unwrap().pages[index].id;
            let keys = crate::app::content_edit::locks::keys_on(session, page);
            let locked = crate::app::content_edit::tracked::subset(&shown, &keys);
            (locked.runs.len(), locked.paths)
        })
    };
    let line = |viewer: &Viewer, index: usize, nth: usize| Selection {
        runs: vec![items(viewer, index).runs[nth].clone()],
        ..Selection::default()
    };
    let move_to = |viewer: &Viewer, index: usize, y: f64| {
        let item = line(viewer, index, 0).runs.remove(0);
        let to = pdf_document::Rect { y, ..item.bbox };
        record(viewer, Command::MoveTextRun { item, to });
    };
    // Page 1: its first line onto the second, which is locked. Page 2: its
    // own line off its place and back onto the copy, which is locked.
    for index in [0, 1] {
        for saved in [false, true] {
            let when = format!("page {index}, saved: {saved}");
            let file = open("repeat-onto", &mut equal());
            let viewer = &file.built.viewer;
            if index == 1 {
                lay_over(viewer);
                let home = items(viewer, 1).runs[0].bbox.y;
                let copy = items(viewer, 1).runs.len() - 1;
                lock(viewer, 1, line(viewer, 1, copy));
                move_to(viewer, 1, home - 90.0);
                move_to(viewer, 1, home);
            } else {
                lock(viewer, 0, line(viewer, 0, 1));
                let onto = items(viewer, 0).runs[1].bbox.y;
                move_to(viewer, 0, onto);
            }
            assert_eq!(locked(viewer, index).0, 1, "{when}");
            if saved {
                save_and_wait(&file);
            } else {
                force_checkpoint_on(viewer, 1 - index);
            }
            let (lines, shapes) = locked(viewer, index);
            assert_eq!(lines, 0, "{when}");
            assert_eq!(shapes.len(), 1, "{when}");
            assert_eq!(shapes[0].bbox.width, 50.0, "{when}");
        }
    }
}

/// Copies the blue shape of page `index` and moves the copy, which takes a
/// checkpoint.
fn force_checkpoint_on(viewer: &Viewer, index: usize) {
    let before = generation(viewer);
    let blue = |viewer: &Viewer| {
        let mut paths = items(viewer, index).paths.into_iter();
        let blue = paths.rfind(|path| path.bbox.width == 60.0);
        Selection {
            paths: vec![blue.expect("the blue one")],
            ..Selection::default()
        }
    };
    let original = blue(viewer);
    crate::app::content_edit::duplicate::duplicate_by(viewer, index, &original, (0.0, 0.0));
    let up = pdf_edit::move_selection(&blue(viewer), 0.0, 60.0);
    record(viewer, up.unwrap());
    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
}
