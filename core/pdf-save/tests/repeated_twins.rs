//! A copy laid exactly over the page's own copy of the same thing: an edit
//! has to reach the one it names, and whatever is queued has to save (#951).

mod editing_session;

use editing_session::*;
use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, PageContent, PageId, Rect};
use pdf_edit::Selection;
use pdf_save::{record_repeat, ImportedSources};

const SECOND: PageId = PageId(1);

/// How the copy, laid over the page's own twin, got there.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Laid {
    Repeated,
    Pasted,
}

#[derive(Debug, Clone, Copy)]
enum What {
    Text,
    Image,
    Shape,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Edit {
    Move,
    Delete,
}

/// One green pixel.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 15, 73, 68, 65, 84, 120, 1, 1, 4, 0, 251, 255, 0, 0, 255, 0,
    2, 2, 1, 0, 65, 21, 221, 66, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const LAID: [Laid; 2] = [Laid::Repeated, Laid::Pasted];
const WHAT: [What; 3] = [What::Text, What::Image, What::Shape];
const EDITS: [Edit; 2] = [Edit::Move, Edit::Delete];

/// Two pages with a word, a picture and a rectangle at the same places. The
/// names are the same on both and what they stand for is not: the first
/// page's word is in Courier, its picture red and its rectangle red, and the
/// second's bold, blue and blue. A small rectangle comes before them on
/// the second.
fn twins() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for (font, sample, colour, before) in [
        ("Courier", [255, 0, 0], "1 0 0 rg", ""),
        ("Courier-Bold", [0, 0, 255], "0 0 1 rg", "0 g 5 5 3 3 re f "),
    ] {
        let font = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => font,
            "Encoding" => "WinAnsiEncoding",
        });
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 20, "Height" => 20,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
            },
            sample.repeat(400),
        ));
        let content = format!(
            "{before}BT /F1 12 Tf 30 60 Td (Same) Tj ET q 60 0 0 40 100 50 cm /Im1 Do Q \
             {colour} 200 50 40 40 re f"
        );
        let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
            "Resources" => dictionary! {
                "Font" => dictionary! { "F1" => font },
                "XObject" => dictionary! { "Im1" => image },
            },
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => kids }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// The second page with the first's three things laid over its own.
fn laid_over(laid: Laid) -> Session {
    let mut session = Session::open(twins());
    let content = session.read();
    let selection = Selection {
        runs: content.text_runs,
        images: content.images,
        paths: content.paths,
    };
    let clip = pdf_save::checkpoint::copy_selection(&session, ImportedSources::none(), &selection)
        .expect("copies");
    match laid {
        Laid::Repeated => {
            record_repeat(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                FIRST,
                clip,
                &[SECOND],
            )
            .expect("repeats");
        }
        Laid::Pasted => {
            let (left, top) = (clip.bbox.x, clip.bbox.y + clip.bbox.height);
            session.paste_clip(SECOND, clip, left, top);
        }
    }
    session
}

/// The places of `what` on `page`: the page's own first, and then the copy.
fn found(page: &PageContent, what: What) -> Vec<Rect> {
    match what {
        What::Text => page.text_runs.iter().map(|run| run.bbox).collect(),
        What::Image => page.images.iter().map(|image| image.bbox).collect(),
        // Past the small one.
        What::Shape => {
            let large = page.paths.iter().filter(|path| path.bbox.width > 10.0);
            large.map(|path| path.bbox).collect()
        }
    }
}

/// `edit` of the `nth` `what` the second page shows, a move going up by `up`.
fn edit_of(session: &Session, what: What, nth: usize, edit: Edit, up: f64) -> Command {
    let page = session.read_page(SECOND);
    let lifted = |bbox: Rect| Rect {
        y: bbox.y + up,
        ..bbox
    };
    match what {
        What::Text => {
            let item = page.text_runs[nth].clone();
            match edit {
                Edit::Move => Command::MoveTextRun {
                    to: lifted(item.bbox),
                    item,
                },
                Edit::Delete => Command::RemoveTextRun(item),
            }
        }
        What::Image => {
            let item = page.images[nth].clone();
            match edit {
                Edit::Move => Command::MoveImage {
                    to: lifted(item.bbox),
                    item,
                },
                Edit::Delete => Command::RemoveImage { item, source: None },
            }
        }
        What::Shape => {
            let mut large = page.paths.iter().filter(|path| path.bbox.width > 10.0);
            let item = large.nth(nth).unwrap().clone();
            match edit {
                Edit::Move => Command::MovePath {
                    to: lifted(item.bbox),
                    item,
                },
                Edit::Delete => Command::RemovePath(item),
            }
        }
    }
}

/// What the saved second page has of `what`, bottom up: how high each is
/// above where they all started, and whether it is the first page's.
fn saved(session: &Session, what: What) -> Vec<(i64, bool)> {
    let saved = Session::open(session.save());
    let page = saved.read_page(SECOND);
    let (width, height, pixels) = raster(saved.bytes.clone(), 1);
    let is_red = |bbox: Rect| {
        let x = (bbox.x + bbox.width / 2.0) as usize;
        let y = height - 1 - (bbox.y + bbox.height / 2.0) as usize;
        pixels[(y * width + x) * 4] > 128
    };
    let object = saved.base.as_lopdf().get_pages()[&2];
    let fonts = pdf_edit::page_object_font_families(saved.base.as_lopdf(), object).unwrap();
    let copied: Vec<bool> = match what {
        What::Text => (page.text_runs.iter())
            .map(|run| fonts[&run.resource_font_name] == "Courier")
            .collect(),
        _ => found(&page, what).into_iter().map(is_red).collect(),
    };
    let boxes = found(&page, what);
    let ground = found(&Session::open(twins()).read_page(SECOND), what)[0].y;
    let mut all: Vec<(i64, bool)> = (boxes.iter().zip(copied))
        .map(|(bbox, copied)| ((bbox.y - ground).round() as i64, copied))
        .collect();
    all.sort();
    all
}

/// Every way to lay the copy, thing and edit there is.
fn each(check: impl Fn(Laid, What, Edit, &str)) {
    for laid in LAID {
        for what in WHAT {
            for edit in EDITS {
                check(laid, what, edit, &format!("{laid:?} {what:?} {edit:?}"));
            }
        }
    }
}

/// The page's own was moved off first: what is left there is the copy, and
/// it is what the edit takes.
#[test]
fn the_copy_left_where_the_page_s_own_was_is_the_one_edited() {
    each(|laid, what, edit, case| {
        let mut session = laid_over(laid);
        let own = edit_of(&session, what, 0, Edit::Move, 100.0);
        session.try_record(own).expect(case);
        let copy = edit_of(&session, what, 1, edit, 50.0);
        session.try_record(copy).expect(case);
        let expected = match edit {
            Edit::Move => vec![(50, true), (100, false)],
            Edit::Delete => vec![(100, false)],
        };
        assert_eq!(saved(&session, what), expected, "{case}");
    });
}

/// With both still there it is the one named that is edited, and the other
/// after it.
#[test]
fn of_two_in_one_place_the_one_named_is_edited() {
    each(|laid, what, edit, case| {
        let mut session = laid_over(laid);
        let copy = edit_of(&session, what, 1, edit, 50.0);
        session.try_record(copy).expect(case);
        let left = if edit == Edit::Move { 2 } else { 1 };
        assert_eq!(found(&session.read_page(SECOND), what).len(), left);
        let own = edit_of(&session, what, 0, Edit::Move, 100.0);
        session.try_record(own).expect(case);
        let expected = match edit {
            Edit::Move => vec![(50, true), (100, false)],
            Edit::Delete => vec![(100, false)],
        };
        assert_eq!(saved(&session, what), expected, "{case}");
    });
}

/// The page's own needs no checkpoint, whatever lies over it.
#[test]
fn the_page_s_own_is_edited_in_the_queue() {
    each(|laid, what, edit, case| {
        let mut session = laid_over(laid);
        let own = edit_of(&session, what, 0, edit, 100.0);
        session.record_in_the_queue(own).expect(case);
        assert_eq!(session.document.pending_edits.entries().len(), 2, "{case}");
        let expected = match edit {
            Edit::Move => vec![(0, true), (100, false)],
            Edit::Delete => vec![(0, true)],
        };
        assert_eq!(saved(&session, what), expected, "{case}");
    });
}

/// Where no checkpoint may be taken the copy is refused, and the queue still
/// saves.
#[test]
fn without_a_checkpoint_the_copy_is_refused_and_the_rest_saves() {
    each(|laid, what, edit, case| {
        for own_moved in [false, true] {
            let mut session = laid_over(laid);
            if own_moved {
                let own = edit_of(&session, what, 0, Edit::Move, 100.0);
                session.record_in_the_queue(own).expect(case);
            }
            let before = session.document.clone();
            let copy = edit_of(&session, what, 1, edit, 50.0);
            let batch = Command::Batch(vec![copy.clone()]);
            for command in [copy, batch] {
                session.record_in_the_queue(command).expect_err(case);
                assert_eq!(session.document, before, "{case}");
            }
            let own_at = if own_moved { 100 } else { 0 };
            let mut expected = vec![(0, true), (own_at, false)];
            expected.sort();
            if !own_moved {
                // One over the other: which is which cannot be seen.
                assert_eq!(saved(&session, what).len(), 2);
                continue;
            }
            assert_eq!(saved(&session, what), expected, "{case}");
        }
    });
}

/// Taking an earlier shape off numbers the ones after it anew, and the
/// number is all that tells two like shapes in one place apart.
#[test]
fn the_page_s_own_shape_is_told_from_its_copy_after_a_deletion() {
    for laid in LAID {
        let mut session = laid_over(laid);
        let small = session.read_page(SECOND).paths[0].clone();
        assert!(small.bbox.width < 10.0);
        session.try_record(Command::RemovePath(small)).unwrap();
        let own = edit_of(&session, What::Shape, 0, Edit::Move, 100.0);
        session.try_record(own).expect("moves");
        assert_eq!(
            saved(&session, What::Shape),
            [(0, true), (100, false)],
            "{laid:?}"
        );
    }
}

/// After a checkpoint a shell may still name an item as it was before it,
/// and is understood. A copy laid since where that one was goes by the very
/// same description, and an edit of it is not one of the other.
#[test]
fn a_copy_laid_after_a_checkpoint_is_not_taken_for_the_one_before() {
    for what in WHAT {
        let case = format!("{what:?}");
        let mut session = Session::open(twins());
        let content = session.read();
        let selection = Selection {
            runs: content.text_runs,
            images: content.images,
            paths: content.paths,
        };
        let clip =
            pdf_save::checkpoint::copy_selection(&session, ImportedSources::none(), &selection)
                .expect("copies");
        let (left, top) = (clip.bbox.x, clip.bbox.y + clip.bbox.height);
        // Each is the second edit in its queue, and so numbered alike.
        let small = session.read_page(SECOND).paths[0].clone();
        session.try_record(Command::RemovePath(small)).unwrap();
        session.paste_clip(SECOND, clip.clone(), left, top);
        let first = edit_of(&session, what, 1, Edit::Move, 50.0);
        session.try_record(first).expect(&case);
        session.paste_clip(SECOND, clip, left, top);
        let second = edit_of(&session, what, 2, Edit::Move, 90.0);
        session.try_record(second).expect(&case);
        let expected = [(0, false), (50, true), (90, true)];
        assert_eq!(saved(&session, what), expected, "{case}");
    }
}

/// Two pages with a small picture and rectangle, green, and a large picture
/// and rectangle over them in the content, red on the first and blue on the
/// second. The pictures are written in the pages: nothing here has a name.
fn nameless() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for (sample, colour) in [([255, 0, 0], "1 0 0 rg"), ([0, 0, 255], "0 0 1 rg")] {
        let mut content = Vec::new();
        for (matrix, sample) in [("3 0 0 3 5 15", [0, 255, 0]), ("60 0 0 40 100 50", sample)] {
            content.extend_from_slice(
                format!("q {matrix} cm BI /W 20 /H 20 /CS /RGB /BPC 8 ID ").as_bytes(),
            );
            content.extend_from_slice(&sample.repeat(400));
            content.extend_from_slice(b" EI Q ");
        }
        content.extend_from_slice(
            format!("0 1 0 rg 5 5 3 3 re f {colour} 200 50 40 40 re f").as_bytes(),
        );
        let content = doc.add_object(Stream::new(dictionary! {}, content));
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
            "Resources" => dictionary! {},
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => kids }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// The large ones of the first page of [`nameless`] laid over the second's,
/// `times` over.
fn nameless_under(laid: Laid, times: usize) -> Session {
    let mut session = Session::open(nameless());
    let content = session.read();
    let selection = Selection {
        images: vec![content.images[1].clone()],
        paths: vec![content.paths[1].clone()],
        ..Selection::default()
    };
    let sources = ImportedSources::none();
    let clip = pdf_save::checkpoint::copy_selection(&session, sources, &selection).unwrap();
    for _ in 0..times {
        let clip = clip.clone();
        if laid == Laid::Pasted {
            let (left, top) = (clip.bbox.x, clip.bbox.y + clip.bbox.height);
            session.paste_clip(SECOND, clip, left, top);
        } else {
            let (document, base) = (&mut session.document, &session.base);
            record_repeat(document, base, sources, FIRST, clip, &[SECOND]).unwrap();
        }
    }
    session
}

/// The `nth` of the second page's pictures or shapes, in paint order: the
/// small one, the page's own large one, and the copies.
fn nth(session: &Session, what: What, nth: usize) -> Selection {
    let page = session.read_page(SECOND);
    match what {
        What::Text => unreachable!("text has a font to its name"),
        What::Image => Selection {
            images: vec![page.images[nth].clone()],
            ..Selection::default()
        },
        What::Shape => Selection {
            paths: vec![page.paths[nth].clone()],
            ..Selection::default()
        },
    }
}

fn both(a: Selection, b: Selection) -> Selection {
    Selection {
        runs: [a.runs, b.runs].concat(),
        images: [a.images, b.images].concat(),
        paths: [a.paths, b.paths].concat(),
    }
}

/// The one edit of a selection of one, as it is recorded when it is alone.
fn alone(batch: Option<Command>) -> Command {
    match batch {
        Some(Command::Batch(mut one)) if one.len() == 1 => one.remove(0),
        other => panic!("{other:?}"),
    }
}

/// How many of `what` the saved second page has, how high each is above the
/// ground and whether it is red.
fn saved_nameless(session: &Session, what: What) -> Vec<(i64, bool)> {
    let saved = Session::open(session.save());
    let page = saved.read_page(SECOND);
    let (width, height, pixels) = raster(saved.bytes.clone(), 1);
    let boxes: Vec<Rect> = match what {
        What::Image => page.images.iter().map(|image| image.bbox).collect(),
        _ => page.paths.iter().map(|path| path.bbox).collect(),
    };
    let mut all: Vec<(i64, bool)> = boxes
        .iter()
        .filter(|bbox| bbox.width > 10.0)
        .map(|bbox| {
            let x = (bbox.x + bbox.width / 2.0) as usize;
            let y = height - 1 - (bbox.y + bbox.height / 2.0) as usize;
            let red = pixels[(y * width + x) * 4] > 128;
            ((bbox.y - 50.0).round() as i64, red)
        })
        .collect();
    all.sort();
    all
}

fn each_nameless(check: impl Fn(Laid, What, &str)) {
    for laid in LAID {
        for what in [What::Image, What::Shape] {
            check(laid, what, &format!("{laid:?} {what:?}"));
        }
    }
}

/// Each deletion numbers what comes after it anew, those of the same step
/// included, whatever order the step names them in.
#[test]
fn deleting_several_at_once_leaves_the_copy_over_them() {
    each_nameless(|laid, what, case| {
        for swapped in [false, true] {
            let mut session = nameless_under(laid, 1);
            let (small, own) = (nth(&session, what, 0), nth(&session, what, 1));
            let members = if swapped {
                both(own, small)
            } else {
                both(small, own)
            };
            let command = pdf_edit::remove_selection(&members).unwrap();
            session.record_in_the_queue(command).expect(case);
            assert_eq!(saved_nameless(&session, what), [(0, true)], "{case}");
        }
    });
}

/// Of two copies over the page's own, both deleted along with what comes
/// first, it is the page's own that is left.
#[test]
fn deleting_every_copy_leaves_the_page_s_own() {
    each_nameless(|laid, what, case| {
        let mut session = nameless_under(laid, 2);
        let copies = both(nth(&session, what, 2), nth(&session, what, 3));
        let members = both(nth(&session, what, 0), copies);
        let command = pdf_edit::remove_selection(&members).unwrap();
        session.try_record(command).expect(case);
        assert_eq!(saved_nameless(&session, what), [(0, false)], "{case}");
    });
}

/// Deleting what was moved first takes the place of the move, which is
/// before what was done to the others since: moved one by one, or together.
#[test]
fn deleting_a_moved_one_does_not_turn_later_edits_to_the_copy() {
    each_nameless(|laid, what, case| {
        for together in [false, true] {
            let mut session = nameless_under(laid, 1);
            let (small, own) = (nth(&session, what, 0), nth(&session, what, 1));
            let up = |items: &Selection| pdf_edit::move_selection(items, 0.0, 100.0);
            if together {
                session
                    .try_record(up(&both(small, own)).unwrap())
                    .expect(case);
            } else {
                session.try_record(alone(up(&small))).expect(case);
                session.try_record(alone(up(&own))).expect(case);
            }
            let small = nth(&session, what, 0);
            let delete = alone(pdf_edit::remove_selection(&small));
            session.try_record(delete).expect(case);
            let expected = [(0, true), (100, false)];
            assert_eq!(
                saved_nameless(&session, what),
                expected,
                "{case} {together}"
            );
        }
    });
}

/// The same with the one deleted inside a step of several, and with no
/// checkpoint to be had: it is refused, or saved right.
#[test]
fn deleting_a_moved_one_of_several_is_right_or_refused() {
    each_nameless(|laid, what, case| {
        for checkpoint in [false, true] {
            let mut session = nameless_under(laid, 1);
            let (small, own) = (nth(&session, what, 0), nth(&session, what, 1));
            let up = |items: &Selection| pdf_edit::move_selection(items, 0.0, 100.0);
            session.try_record(up(&small).unwrap()).expect(case);
            session.try_record(alone(up(&own))).expect(case);
            let delete = pdf_edit::remove_selection(&nth(&session, what, 0)).unwrap();
            if checkpoint {
                session.try_record(delete).expect(case);
            } else {
                session.record_in_the_queue(delete).expect_err(case);
            }
            let expected = [(0, true), (100, false)];
            assert_eq!(saved_nameless(&session, what), expected, "{case}");
        }
    });
}

/// A copy already in the file is as good as one in the queue: the shapes of
/// a page saved or written by a checkpoint are told apart no better.
#[test]
fn a_copy_already_in_the_file_is_not_taken_for_the_page_s_own() {
    each_nameless(|laid, what, case| {
        for moved in [false, true] {
            let mut session = Session::open(nameless_under(laid, 1).save());
            let up = |items: &Selection| alone(pdf_edit::move_selection(items, 0.0, 100.0));
            let delete = |items: &Selection| alone(pdf_edit::remove_selection(items));
            if moved {
                session.try_record(up(&nth(&session, what, 0))).expect(case);
                session.try_record(up(&nth(&session, what, 1))).expect(case);
                session
                    .try_record(delete(&nth(&session, what, 0)))
                    .expect(case);
            } else {
                session
                    .try_record(delete(&nth(&session, what, 0)))
                    .expect(case);
                session.try_record(up(&nth(&session, what, 0))).expect(case);
            }
            let expected = [(0, true), (100, false)];
            assert_eq!(saved_nameless(&session, what), expected, "{case} {moved}");
        }
    });
}

/// The line under a word is a shape, and one less once the word is gone.
#[test]
fn a_shape_is_told_from_its_copy_after_an_underlined_word_is_deleted() {
    for laid in LAID {
        let mut session = Session::open(twins());
        let item = session.read_page(SECOND).text_runs[0].clone();
        let from = pdf_document::TextRunLook {
            bold: true,
            ..Default::default()
        };
        let to = pdf_document::TextRunLook {
            underline: true,
            ..from
        };
        session
            .try_record(Command::RestyleTextRun { item, from, to })
            .expect("underlines");
        // The first page's red one and a copy of the page's own over it, both
        // painted after the line.
        let mut session = Session::open(session.save());
        let red = session.read().paths[0].clone();
        let shown = session.read_page(SECOND).paths;
        let blue = shown.iter().find(|path| path.bbox.width == 40.0).unwrap();
        for (from, path) in [(FIRST, red), (SECOND, blue.clone())] {
            let sources = ImportedSources::none();
            let path = Selection {
                paths: vec![path],
                ..Selection::default()
            };
            let clip = pdf_save::checkpoint::copy_selection(&session, sources, &path).unwrap();
            let (left, top) = (clip.bbox.x, clip.bbox.y + clip.bbox.height);
            if laid == Laid::Pasted || from == SECOND {
                session.paste_clip(SECOND, clip, left, top);
            } else {
                let (document, base) = (&mut session.document, &session.base);
                record_repeat(document, base, sources, from, clip, &[SECOND]).unwrap();
            }
        }
        let mut session = Session::open(session.save());
        let word = session.read_page(SECOND).text_runs[0].clone();
        session.try_record(Command::RemoveTextRun(word)).unwrap();
        let shapes = session.read_page(SECOND).paths;
        let copies: Vec<_> = shapes
            .iter()
            .filter(|path| path.bbox.width == 40.0)
            .collect();
        let item = copies[1].clone();
        let to = Rect {
            y: item.bbox.y + 100.0,
            ..item.bbox
        };
        session
            .try_record(Command::MovePath { item, to })
            .expect("moves");
        // Blue again on top of what is left.
        let expected = [(0, false), (0, false), (100, true)];
        assert_eq!(saved(&session, What::Shape), expected, "{laid:?}");
    }
}

/// A picture laid under the whole page comes before every other.
#[test]
fn the_page_s_own_picture_is_told_from_its_copy_over_a_background() {
    for laid in LAID {
        let mut session = nameless_under(laid, 1);
        let watermark = pdf_document::Watermark {
            pages: vec![SECOND],
            mark: pdf_document::WatermarkMark::Image {
                bytes: PNG.to_vec(),
                scale: 0.02,
            },
            opacity: 1.0,
            rotation_degrees: 0.0,
            layer: pdf_document::WatermarkLayer::UnderContent,
        };
        let mut log = std::mem::take(&mut session.document.pending_edits);
        assert!(log.apply(&mut session.document, Command::AddWatermark(watermark)));
        session.document.pending_edits = log;
        let own = nth(&session, What::Image, 1);
        let up = alone(pdf_edit::move_selection(&own, 0.0, 200.0));
        session.try_record(up).expect("moves");
        let expected = [(0, true), (200, false)];
        assert_eq!(saved_nameless(&session, What::Image), expected, "{laid:?}");
    }
}

/// The second page of [`twins`] with its word again, in red, over the first.
fn equal_words() -> Session {
    let mut doc = lopdf::Document::load_mem(&twins()).unwrap();
    let page = doc.get_pages()[&2];
    let mut content = doc.get_page_content(page);
    content.extend_from_slice(b" 1 0 0 rg BT /F1 12 Tf 30 160 Td (Same) Tj ET");
    doc.change_page_content(page, content).unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

/// How high each word of the saved second page is over the first, and
/// whether it is the red one.
fn saved_words(session: &Session) -> Vec<(i64, bool)> {
    let saved = Session::open(session.save());
    let ground = Session::open(twins()).read_page(SECOND).text_runs[0].bbox.y;
    let sources = ImportedSources::none();
    let runs = saved.read_page(SECOND).text_runs;
    let mut words: Vec<_> = (runs.iter())
        .map(|run| {
            let style = pdf_save::text_run_style_of(&saved.document, &saved.base, sources, run);
            let red = style.unwrap().unwrap().fill_rgb[0] > 0.5;
            ((run.bbox.y - ground).round() as i64, red)
        })
        .collect();
    words.sort();
    words
}

/// A word moved is painted last once it is written, so of two equal ones at
/// one place nothing says which is which until then: neither is edited but
/// by moving the same one on.
#[test]
fn a_word_under_an_equal_one_moved_onto_it_is_not_guessed_at() {
    for edit in EDITS {
        for nth in [0, 1] {
            let case = format!("{edit:?} {nth}");
            let mut session = equal_words();
            let onto = edit_of(&session, What::Text, 0, Edit::Move, 100.0);
            session.try_record(onto).expect(&case);
            let next = edit_of(&session, What::Text, nth, edit, 50.0);
            let batch = Command::Batch(vec![next.clone()]);
            if (edit, nth) == (Edit::Move, 0) {
                session.try_record(next).expect(&case);
                assert_eq!(saved_words(&session), [(100, true), (150, false)], "{case}");
                continue;
            }
            for command in [next, batch] {
                let before = session.document.clone();
                session.try_record(command).expect_err(&case);
                assert_eq!(session.document, before, "{case}");
            }
            assert_eq!(saved_words(&session), [(100, false), (100, true)], "{case}");
            // Written, they are told apart: the one moved is over the other.
            let mut session = Session::open(session.save());
            let top = edit_of(&session, What::Text, 1, edit, 50.0);
            session.try_record(top).expect(&case);
            let expected = match edit {
                Edit::Move => vec![(100, true), (150, false)],
                Edit::Delete => vec![(100, true)],
            };
            assert_eq!(saved_words(&session), expected, "{case}");
        }
    }
}

/// The page's own word taken off its place and put back is over the copy
/// once written, and under it as shown.
#[test]
fn a_copy_the_page_s_own_word_was_moved_onto_is_not_guessed_at() {
    for laid in LAID {
        for edit in EDITS {
            let case = format!("{laid:?} {edit:?}");
            let mut session = laid_over(laid);
            for up in [100.0, -100.0] {
                let own = edit_of(&session, What::Text, 0, Edit::Move, up);
                session.try_record(own).expect(&case);
            }
            let copy = edit_of(&session, What::Text, 1, edit, 50.0);
            session.try_record(copy).expect_err(&case);
            assert_eq!(
                saved(&session, What::Text),
                [(0, false), (0, true)],
                "{case}"
            );
            // The order of everything else is as good as ever.
            let shape = edit_of(&session, What::Shape, 1, Edit::Move, 50.0);
            session.try_record(shape).expect(&case);
            assert_eq!(
                saved(&session, What::Shape),
                [(0, false), (50, true)],
                "{case}"
            );
        }
    }
}

/// A word with no line under or through it takes no shape along: where no
/// checkpoint may be taken, the shapes are still edited after it is gone.
#[test]
fn deleting_a_plain_word_leaves_the_shapes_to_be_edited() {
    for laid in LAID {
        let mut session = laid_over(laid);
        let word = edit_of(&session, What::Text, 0, Edit::Delete, 0.0);
        session.record_in_the_queue(word).expect("deletes");
        let own = edit_of(&session, What::Shape, 0, Edit::Move, 100.0);
        session.record_in_the_queue(own).expect("moves");
        assert_eq!(
            saved(&session, What::Shape),
            [(0, true), (100, false)],
            "{laid:?}"
        );
    }
}

/// A second page of words alone, each with its height over the ground of
/// [`saved_words`] and whether it is red.
fn words(words: &[(&str, i64, bool)]) -> Session {
    let mut doc = lopdf::Document::load_mem(&twins()).unwrap();
    let page = doc.get_pages()[&2];
    let content: String = (words.iter())
        .map(|(text, up, red)| {
            let colour = if *red { "1 0 0 rg" } else { "0 0 1 rg" };
            let y = 60 + up;
            format!("{colour} BT /F1 12 Tf 30 {y} Td ({text}) Tj ET ")
        })
        .collect();
    doc.change_page_content(page, content.into_bytes()).unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

/// The `nth` words of the second page.
fn runs(session: &Session, nth: &[usize]) -> Selection {
    let shown = session.read_page(SECOND).text_runs;
    Selection {
        runs: nth.iter().map(|nth| shown[*nth].clone()).collect(),
        ..Selection::default()
    }
}

/// Of two equal words in one place the one left out of a step stays, though
/// the step numbers them anew before it comes to the other.
#[test]
fn a_word_left_out_of_a_step_is_not_taken_for_its_twin_in_it() {
    let equal = || words(&[("Top", 100, true), ("Same", 0, true), ("Same", 0, false)]);
    let removed = |session: &Session| {
        let members = runs(session, &[0, 1]);
        [
            pdf_edit::remove_selection(&members).unwrap(),
            pdf_edit::remove_block(&members.runs).unwrap(),
            // In the order a caller of its own may name them.
            Command::Batch(
                members
                    .runs
                    .into_iter()
                    .map(Command::RemoveTextRun)
                    .collect(),
            ),
        ]
    };
    for which in 0..3 {
        let mut session = equal();
        let command = removed(&session)[which].clone();
        session.record_in_the_queue(command).expect("removes");
        assert_eq!(saved_words(&session), [(0, false)], "{which}");
    }
    let mut session = equal();
    let members = runs(&session, &[0, 1]);
    let up = pdf_edit::move_selection(&members, 0.0, 30.0).unwrap();
    session.record_in_the_queue(up).expect("moves");
    assert_eq!(saved_words(&session), [(0, false), (30, true), (130, true)]);
}

/// A step that has both twins, or lines equal at even spaces, is an ordinary
/// one.
#[test]
fn a_block_with_equal_lines_is_moved_in_the_queue() {
    for (page, expected) in [
        (
            [("Top", 60, true), ("Same", 0, true), ("Same", 0, true)],
            [20, 20, 80],
        ),
        (
            [("Same", 40, true), ("Same", 20, true), ("Same", 0, true)],
            [20, 40, 60],
        ),
    ] {
        let mut session = words(&page);
        let block = runs(&session, &[0, 1, 2]);
        let up = pdf_edit::move_selection(&block, 0.0, 20.0).unwrap();
        session.record_in_the_queue(up).expect("moves");
        assert_eq!(saved_words(&session), expected.map(|up| (up, true)));
        let on = pdf_edit::move_selection(&runs(&session, &[0, 1, 2]), 0.0, 20.0).unwrap();
        session.record_in_the_queue(on).expect("moves again");
        assert_eq!(saved_words(&session), expected.map(|up| (up + 20, true)));
    }
}

/// The size of each word of the saved second page, and whether it is the
/// first page's.
fn saved_sizes(session: &Session) -> Vec<(bool, i64)> {
    let saved = Session::open(session.save());
    let object = saved.base.as_lopdf().get_pages()[&2];
    let fonts = pdf_edit::page_object_font_families(saved.base.as_lopdf(), object).unwrap();
    let runs = saved.read_page(SECOND).text_runs;
    let offers = pdf_edit::text_style_offer(saved.base.as_lopdf(), object, &runs).unwrap();
    let mut all: Vec<_> = (runs.iter().zip(offers))
        .map(|(run, offer)| {
            let copied = fonts[&run.resource_font_name] == "Courier";
            (copied, offer.style.font_size.round() as i64)
        })
        .collect();
    all.sort();
    all
}

/// Doubles the `nth` word of the second page.
fn doubled(session: &Session, nth: usize) -> Command {
    let run = session.read_page(SECOND).text_runs[nth].clone();
    Command::SetTextStyle {
        texts: vec![pdf_document::StyledText::single(run)],
        family: None,
        size: Some(24.0),
        fill: None,
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

#[test]
fn of_two_words_in_one_place_the_one_named_takes_the_size() {
    for laid in LAID {
        let case = format!("{laid:?}");
        let mut session = laid_over(laid);
        session.try_record(doubled(&session, 1)).expect(&case);
        assert_eq!(saved_sizes(&session), [(false, 12), (true, 24)], "{case}");

        let mut session = laid_over(laid);
        session
            .record_in_the_queue(doubled(&session, 0))
            .expect(&case);
        assert_eq!(saved_sizes(&session), [(false, 24), (true, 12)], "{case}");

        // Where the page's own was, it is the copy that is there now.
        let mut session = laid_over(laid);
        let own = edit_of(&session, What::Text, 0, Edit::Move, 100.0);
        session.try_record(own).expect(&case);
        session.try_record(doubled(&session, 1)).expect(&case);
        assert_eq!(saved_sizes(&session), [(false, 12), (true, 24)], "{case}");
    }
}

#[test]
fn without_a_checkpoint_the_copy_takes_no_size() {
    for laid in LAID {
        let mut session = laid_over(laid);
        let before = session.document.clone();
        session
            .record_in_the_queue(doubled(&session, 1))
            .expect_err("which one cannot be told");
        assert_eq!(session.document, before, "{laid:?}");
    }
}
