//! A run's background: put behind it, read back, given another colour, taken
//! off, and refused where it could not be seen or would show elsewhere. That
//! it is behind the letters is `pdf-save/tests/text_background.rs`'s to tell.

use crate::fixture::{document_with_content, document_with_streams, helvetica_resources};
use crate::parse::{read_located_content, read_page_object_content};
use crate::{
    set_text_run_background, text_run_background, text_run_look, BackgroundRefusal, EditError,
};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use pdf_document::{PageContent, PageId, Rect, TextRunLook};

const YELLOW: [f64; 3] = [1.0, 0.9, 0.2];
const GREEN: [f64; 3] = [0.0, 0.8, 0.0];
const HELLO: &[u8] = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET";

fn content(document: &Document, page: ObjectId) -> PageContent {
    read_page_object_content(document, page, PageId(0)).expect("the page parses")
}

fn set(
    document: &mut Document,
    page: ObjectId,
    text: &str,
    to: Option<[f64; 3]>,
) -> Result<(), EditError> {
    let runs = content(document, page).text_runs;
    let run = runs.iter().find(|run| run.text == text).expect("the run");
    set_text_run_background(document, page, run, to)
}

fn background(document: &Document, page: ObjectId, text: &str) -> Option<[f64; 3]> {
    let runs = content(document, page).text_runs;
    let run = runs.iter().find(|run| run.text == text).expect("the run");
    text_run_background(document, page, run).expect("read")
}

fn page(content: &[u8]) -> (Document, ObjectId) {
    document_with_content(content, helvetica_resources())
}

fn bytes(document: &Document, page: ObjectId) -> Vec<u8> {
    let streams = read_located_content(document, page).unwrap().streams;
    let streams: Vec<_> = streams.into_iter().map(|stream| stream.bytes).collect();
    streams.join(&b'\n')
}

fn words(bytes: &[u8]) -> Vec<&[u8]> {
    let words = bytes.split(u8::is_ascii_whitespace);
    words.filter(|word| !word.is_empty()).collect()
}

fn reopened(document: &mut Document) -> Document {
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    Document::load_mem(&bytes).unwrap()
}

fn close(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 1e-6
        && (a.y - b.y).abs() < 1e-6
        && (a.width - b.width).abs() < 1e-6
        && (a.height - b.height).abs() < 1e-6
}

/// Text lying every way, each page with the run "Hello" in it.
const PAGES: [&[u8]; 11] = [
    HELLO,
    b"0.5 0 0 0.5 10 20 cm BT /F1 12 Tf 0 2 -2 0 300 400 Tm (Hello) Tj ( world) Tj ET",
    b"BT /F1 1 Tf 9 5 -5 9 100 300 Tm 3 Ts (Hello) Tj 0 Ts ( world) Tj ET",
    b"q 0.001 0 0 0.001 0 0 cm BT /F1 12000 Tf 100000 700000 Td (Hello) Tj ET Q 5 5 9 9 re f",
    b"1 g 0 0 612 792 re f 0 g BT /F1 12 Tf 100 700 Td (Hello) Tj ET",
    b"1 g 0 0 612 792 re f 0 g /P <</MCID 0>> BDC BT /F1 12 Tf 100 700 Td (Hello) Tj ET EMC",
    b"/P BMC q 90 690 99 30 re W n 2 0 0 2 0 0 cm BT /F1 12 Tf 50 350 Td (Hello) Tj ET Q EMC",
    b"BT /F1 12 Tf 100 700 Td (above) Tj 0 -14 Td (Hello) Tj ET 300 300 50 20 re f",
    b"BT /F1 -12 Tf 200 700 Td (Hello) Tj ET",
    b"BT /F1 12 Tf -1 0 0 1 200 700 Tm (Hello) Tj ( world) Tj ET",
    b"BT /F1 12 Tf 80 Tz 1 0 0.2 1 100 700 Tm (Hello) Tj ET",
];

#[test]
fn a_background_is_set_changed_and_taken_off() {
    for source in PAGES {
        let name = String::from_utf8_lossy(source);
        let (mut document, page) = page(source);
        let before = content(&document, page);
        assert_eq!(background(&document, page, "Hello"), None);

        set(&mut document, page, "Hello", Some(YELLOW)).expect(&name);
        let mut document = reopened(&mut document);
        assert_eq!(background(&document, page, "Hello"), Some(YELLOW), "{name}");
        let with = content(&document, page);
        assert_eq!(with.text_runs, before.text_runs, "{name}");
        assert_eq!(with.paths.len(), before.paths.len() + 1, "{name}");

        set(&mut document, page, "Hello", Some(GREEN)).expect(&name);
        assert_eq!(background(&document, page, "Hello"), Some(GREEN), "{name}");
        assert_eq!(content(&document, page).paths, with.paths, "in place");

        set(&mut document, page, "Hello", None).expect(&name);
        assert_eq!(background(&document, page, "Hello"), None, "{name}");
        assert_eq!(words(&bytes(&document, page)), words(source));
    }
}

#[test]
fn it_covers_the_box_of_its_run() {
    // The slanted one apart: a box is upright under leaning letters.
    for source in &PAGES[..10] {
        let (mut document, page) = page(source);
        let before = content(&document, page);
        set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
        let run = before.text_runs.iter().find(|run| run.text == "Hello");
        let bbox = run.unwrap().bbox;
        let added: Vec<_> = (content(&document, page).paths.into_iter())
            .filter(|path| before.paths.iter().all(|own| !close(own.bbox, path.bbox)))
            .collect();
        assert_eq!(added.len(), 1);
        assert!(close(added[0].bbox, bbox), "{:?} {bbox:?}", added[0].bbox);
    }
}

#[test]
fn two_runs_of_a_text_object_have_one_each() {
    let (mut document, page) = page(HELLO);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    assert_eq!(background(&document, page, " world"), None);
    set(&mut document, page, " world", Some(GREEN)).unwrap();
    assert_eq!(background(&document, page, "Hello"), Some(YELLOW));

    set(&mut document, page, "Hello", None).unwrap();
    assert_eq!(background(&document, page, "Hello"), None);
    assert_eq!(background(&document, page, " world"), Some(GREEN));
}

#[test]
fn it_is_no_line_of_its_run() {
    let (mut document, page) = page(HELLO);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    let run = content(&document, page).text_runs.remove(0);
    let look = text_run_look(&document, page, &run).unwrap().look;
    assert_eq!(look, TextRunLook::default());
    assert!(crate::run_lines(&document, page).unwrap().is_empty());
}

/// A producer's own shading: as far as anything can tell, a table cell.
#[test]
fn a_box_the_file_draws_behind_the_text_is_not_a_background() {
    let source = b"1 1 0 rg 100 697 27.336 12 re f 0 g BT /F1 12 Tf 100 700 Td (Hello) Tj ET";
    let (mut document, page) = page(source);
    assert_eq!(background(&document, page, "Hello"), None);
    set(&mut document, page, "Hello", None).unwrap();
    assert_eq!(bytes(&document, page), source);
}

/// Taken off, it would take what else is between its tags with it.
#[test]
fn a_tag_around_anything_else_is_not_a_background() {
    let own = "q 1 0 0 1 0 0 cm 1 0 0 1 0 0 cm 1 0 0 1 100 700 cm 1 1 0 rg 0 -3 27.336 12 re f";
    for more in ["Q BT /F1 9 Tf (Hi) Tj ET", "/Im0 Do Q", "/P BMC Q EMC", ""] {
        let source =
            format!("/VBackground BMC {own} {more} EMC BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let (mut document, page) = page(source.as_bytes());
        set(&mut document, page, "Hello", None).unwrap();
        assert_eq!(bytes(&document, page), source.as_bytes());
    }
}

#[test]
fn another_page_with_the_same_contents_is_left_alone() {
    let (mut document, first) = page(HELLO);
    let copy = document.get_object(first).unwrap().clone();
    let second = document.add_object(copy);
    for to in [Some(YELLOW), Some(GREEN), None] {
        set(&mut document, first, "Hello", to).unwrap();
        assert_eq!(background(&document, first, "Hello"), to);
        assert_eq!(bytes(&document, second), HELLO);
    }
}

/// The text object opens in one stream and shows its text in the next.
#[test]
fn it_goes_in_the_stream_before_when_the_text_starts_there() {
    let streams: [&[u8]; 2] = [b"0 g BT /F1 12 Tf", b"100 700 Td (Hello) Tj ET"];
    let (mut document, page) = document_with_streams(&streams, helvetica_resources());
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    assert_eq!(background(&document, page, "Hello"), Some(YELLOW));
    let located = read_located_content(&document, page).unwrap();
    assert_eq!(located.streams[1].bytes, streams[1]);
}

fn refused(source: &[u8], resources: lopdf::Dictionary, to: [f64; 3], why: BackgroundRefusal) {
    let name = String::from_utf8_lossy(source);
    let (mut document, page) = document_with_content(source, resources);
    let before = document.objects.clone();
    let refusal = set(&mut document, page, "Hello", Some(to));
    assert_eq!(refusal, Err(EditError::BackgroundRefused(why)), "{name}");
    assert_eq!(document.objects, before, "{name}");
}

#[test]
fn what_cannot_have_one_is_refused_and_left_as_it_was() {
    use BackgroundRefusal::*;
    let text = "BT /F1 12 Tf 100 700 Td (Hello) Tj ET";
    for (source, why) in [
        // Painted over the only place the colour could go.
        (
            format!("/P BMC 1 g 0 0 612 792 re f 0 g {text} EMC"),
            Covered,
        ),
        (
            format!(
                "/P BMC q 200 0 0 200 90 600 cm BI /W 1 /H 1 /CS /G /BPC 8 ID x EI Q {text} EMC"
            ),
            Covered,
        ),
        (format!("90 690 28 30 re f {text}"), Covered),
        (format!("/OC /L1 BDC /P BMC {text} EMC EMC"), Optional),
        (format!("/P BMC /Sh0 sh {text} EMC"), Covered),
        (text.replace("(H", "3 Tr (H"), Invisible),
        (text.replace("(H", "7 Tr (H"), Invisible),
        (text.replace("100 700 Td", "0 0 0 0 100 700 Tm"), NoArea),
        (text.replace("12 Tf", "0 Tf"), NoArea),
        (text.replace("100 700", &"9".repeat(400)), NoArea),
        (
            format!("/P BMC BT /F1 99 Tf 7 Tr 90 690 Td (O) Tj 0 Tr ET {text} EMC"),
            TextClip,
        ),
    ] {
        refused(source.as_bytes(), helvetica_resources(), YELLOW, why);
    }
    for wrong in [1.1, -0.1, f64::NAN] {
        refused(HELLO, helvetica_resources(), [0.0, wrong, 0.0], Colour);
    }
}

#[test]
fn what_is_between_and_hides_nothing_does_not_refuse_it() {
    let source =
        b"/P BMC 0 0 90 792 re f 99 600 200 200 re S BT /F1 12 Tf 100 700 Td (Hello) Tj ET EMC";
    let (mut document, page) = page(source);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    assert_eq!(background(&document, page, "Hello"), Some(YELLOW));
}

#[test]
fn text_in_a_form_is_refused() {
    let form = Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "Resources" => helvetica_resources(),
            "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        },
        HELLO.to_vec(),
    );
    let resources = dictionary! { "XObject" => dictionary! { "Fm0" => form } };
    refused(b"/Fm0 Do", resources, YELLOW, BackgroundRefusal::InForm);
}

#[test]
fn text_written_downwards_is_refused() {
    let mut resources = helvetica_resources();
    let Ok(Object::Dictionary(fonts)) = resources.get_mut(b"Font") else {
        unreachable!("it has fonts");
    };
    let font = fonts.get_mut(b"F1").unwrap().as_dict_mut().unwrap();
    font.set("Encoding", "Identity-V");
    refused(HELLO, resources, YELLOW, BackgroundRefusal::Vertical);
}

#[test]
fn it_goes_when_its_run_is_deleted() {
    for source in PAGES {
        let name = String::from_utf8_lossy(source);
        let (mut plain, plain_page) = page(source);
        let (mut document, page) = page(source);
        set(&mut document, page, "Hello", Some(YELLOW)).expect(&name);
        remove(&mut plain, plain_page, "Hello");
        remove(&mut document, page, "Hello");
        assert_eq!(content(&document, page), content(&plain, plain_page));
        assert_eq!(
            words(&bytes(&document, page)),
            words(&bytes(&plain, plain_page))
        );
    }
}

fn remove(document: &mut Document, page: ObjectId, text: &str) {
    let runs = content(document, page).text_runs;
    let run = runs.iter().find(|run| run.text == text).expect("the run");
    crate::remove_text_run(document, page, run).expect("removed");
}

const LINED: TextRunLook = TextRunLook {
    bold: false,
    italic: false,
    underline: true,
    strike: true,
};

/// A yellow "Hello" with both lines and a green " world", all in one stream,
/// where each part taken out moves those after it.
fn in_one_stream(lines_first: bool) -> (Document, ObjectId) {
    let (mut document, page_object) = page(HELLO);
    set(&mut document, page_object, "Hello", Some(YELLOW)).unwrap();
    set(&mut document, page_object, " world", Some(GREEN)).unwrap();
    let run = content(&document, page_object).text_runs.remove(0);
    let plain = TextRunLook::default();
    crate::restyle_text_run(&mut document, page_object, &run, plain, LINED).unwrap();
    let located = read_located_content(&document, page_object).unwrap();
    let mut streams: Vec<_> = located.streams.into_iter().map(|own| own.bytes).collect();
    if lines_first {
        streams.rotate_left(1);
    }
    streams.push(b"300 300 50 20 re f".to_vec());
    let (document, page) = page(&streams.join(&b'\n'));
    assert_eq!(content(&document, page).paths.len(), 5);
    (document, page)
}

#[test]
fn it_goes_with_the_lines_of_its_run_and_leaves_its_neighbours() {
    for lines_first in [false, true] {
        let hello = ("Hello", " world", GREEN, 2);
        for (gone, kept, colour, shapes) in [hello, (" world", "Hello", YELLOW, 4)] {
            let (mut document, page) = in_one_stream(lines_first);
            remove(&mut document, page, gone);
            assert_eq!(background(&document, page, kept), Some(colour));
            let left = content(&document, page).paths.len();
            assert_eq!(left, shapes, "{lines_first} {gone}");
        }
    }
}

#[test]
fn a_refused_delete_leaves_it() {
    let (mut document, page) = page(HELLO);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    let mut stale = content(&document, page).text_runs.remove(0);
    stale.text = "Other".to_string();
    let before = document.objects.clone();
    crate::remove_text_run(&mut document, page, &stale).expect_err("refused");
    assert_eq!(document.objects, before);
}

/// Bold made by showing the word twice, over one box.
#[test]
fn it_stays_while_another_run_has_it() {
    let twins = b"BT /F1 12 Tf 100 700 Td (Hello) Tj 0.3 0 Td (Hello) Tj ET";
    for first in [0, 1] {
        let (mut document, page) = page(twins);
        set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
        for (index, left) in [(first, true), (0, false)] {
            let run = content(&document, page).text_runs.remove(index);
            crate::remove_text_run(&mut document, page, &run).unwrap();
            let boxes = content(&document, page).paths.len();
            assert_eq!(boxes, usize::from(left));
        }
    }
}

/// Moves the first run showing `text`, and tells where its box should be.
fn shift(document: &mut Document, page: ObjectId, text: &str) -> Result<Rect, EditError> {
    let runs = content(document, page).text_runs;
    let run = runs.iter().find(|run| run.text == text).expect("the run");
    let to = Rect {
        x: run.bbox.x + 37.0,
        y: run.bbox.y - 61.0,
        ..run.bbox
    };
    crate::move_text_run(document, page, run, to).map(|()| to)
}

fn drawn(document: &Document, page: ObjectId) -> Vec<Rect> {
    let located = read_located_content(document, page).unwrap();
    let boxes = crate::restyle::background::all(&located).into_iter();
    boxes.map(|own| own.bbox).collect()
}

#[test]
fn it_goes_where_its_run_goes() {
    for source in PAGES {
        let name = String::from_utf8_lossy(source);
        let (mut document, page) = page(source);
        let before = content(&document, page);
        set(&mut document, page, "Hello", Some(YELLOW)).expect(&name);
        let mut to = drawn(&document, page)[0];
        for _ in 0..2 {
            shift(&mut document, page, "Hello").expect(&name);
            (to.x, to.y) = (to.x + 37.0, to.y - 61.0);
            let mut document = reopened(&mut document);
            assert_eq!(background(&document, page, "Hello"), Some(YELLOW), "{name}");
            let [own] = drawn(&document, page).try_into().expect("one box");
            assert!(close(own, to), "{name}: {own:?} {to:?}");

            let now = content(&document, page);
            for was in before.text_runs.iter().filter(|run| run.text != "Hello") {
                let is = now.text_runs.iter().find(|run| run.text == was.text);
                assert!(close(is.unwrap().bbox, was.bbox), "{name}");
            }
            let others = now.paths.iter().filter(|path| path.bbox != own);
            let others: Vec<_> = others.map(|path| path.bbox).collect();
            let were: Vec<_> = before.paths.iter().map(|path| path.bbox).collect();
            assert_eq!(others, were, "{name}");
            set(&mut document, page, "Hello", Some(GREEN)).unwrap();
            assert_eq!(drawn(&document, page), [own], "in place");
        }
        remove(&mut document, page, "Hello");
        assert_eq!(drawn(&document, page), []);
    }
}

#[test]
fn a_run_that_shares_it_moves_with_one_of_its_own() {
    let twins = b"BT /F1 12 Tf 100 700 Td (Hello) Tj 0.3 0 Td (Hello) Tj ET";
    let (mut document, page) = page(twins);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    let old = drawn(&document, page)[0];
    let to = shift(&mut document, page, "Hello").unwrap();
    let [left, own] = drawn(&document, page).try_into().expect("two boxes");
    assert!(left == old && close(own, to));
    for run in content(&document, page).text_runs {
        let colour = text_run_background(&document, page, &run);
        assert_eq!(colour, Ok(Some(YELLOW)));
    }
}

#[test]
fn a_refused_move_leaves_it() {
    let (mut document, page) = page(b"BT /F1 12 Tf 14 TL 100 700 Td 0 0 (Hello) \" ET");
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    let before = document.objects.clone();
    shift(&mut document, page, "Hello").expect_err("refused");
    assert_eq!(document.objects, before);
}

#[test]
fn it_moves_under_the_lines_of_its_run() {
    for lines_first in [false, true] {
        for texts in [&["Hello"][..], &[" world"], &["Hello", "Hello", " world"]] {
            let (mut document, page) = in_one_stream(lines_first);
            for text in texts {
                let to = shift(&mut document, page, text).unwrap();
                assert!(drawn(&document, page).iter().any(|own| close(*own, to)));
            }
            assert_eq!(background(&document, page, "Hello"), Some(YELLOW));
            assert_eq!(background(&document, page, " world"), Some(GREEN));
            let now = content(&document, page);
            assert_eq!(now.paths.len(), 5, "{lines_first} {texts:?}");
            let run = now
                .text_runs
                .iter()
                .find(|run| run.text == "Hello")
                .unwrap();
            let look = text_run_look(&document, page, run).unwrap().look;
            assert_eq!(look, LINED, "{lines_first} {texts:?}");
            if texts[0] == "Hello" {
                let own = now.paths.iter().find(|path| close(path.bbox, run.bbox));
                let lines = crate::run_lines(&document, page).unwrap();
                assert!(lines.iter().all(|(_, line)| *line > own.unwrap().id));
            }
        }
    }
}
