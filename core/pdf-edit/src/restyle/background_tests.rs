//! A run's background: put behind it, read back, given another colour, taken
//! off, and refused where it could not be seen or would show elsewhere. That
//! it is behind the letters is `pdf-save/tests/text_background.rs`'s to tell.

use crate::fixture::{document_with_content, document_with_streams, helvetica_resources};
use crate::parse::{read_located_content, read_page_object_content};
use crate::{
    set_text_run_background, text_run_background, text_run_look, BackgroundRefusal, EditError,
    TextChange,
};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use pdf_document::{
    Arrange, FontFamily, LineAlign, LineAnchor, PageContent, PageId, Rect, Restack, StyledText,
    TextRun, TextRunLook,
};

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
    let run = content(&document, page).text_runs.remove(0);
    crate::replace_text_run(&mut document, page, &run, "日").expect_err("refused");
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

/// Changes of text that its background follows: size, family and spacing.
fn changes() -> [TextChange; 5] {
    let times = Some(FontFamily::TimesRoman);
    [
        (None, times, None),
        (Some(31.0), None, None),
        (None, None, Some(1.5)),
        (Some(7.0), None, None),
        (Some(20.0), times, None),
    ]
    .map(|(size, family, letter_spacing)| TextChange {
        size,
        family,
        letter_spacing,
        ..TextChange::default()
    })
}

/// Gives the runs showing `texts` the style `asked`.
fn style(document: &mut Document, page: ObjectId, texts: &[&str], asked: TextChange) {
    let all = content(document, page).text_runs;
    let named = |run: &&TextRun| texts.contains(&run.text.as_str());
    let runs: Vec<_> = all.iter().filter(named).cloned().collect();
    let texts = match asked.arrange {
        Some(_) => vec![crate::arranged_text(document, page, &runs, asked).unwrap()],
        None => crate::styled_texts(&all, &runs),
    };
    crate::set_text_style(document, page, &texts, asked).unwrap();
}

/// Holds the page to have, for each run named, a box around it in its colour.
fn hold(document: &Document, page: ObjectId, own: &[(&str, [f64; 3])], name: &str) {
    let boxes = drawn(document, page);
    let runs = read_located_content(document, page).unwrap().text_runs;
    assert_eq!(boxes.len(), own.len(), "{name}");
    for (text, rgb) in own {
        assert_eq!(background(document, page, text), Some(*rgb), "{name}");
        // That of the run, but upright under leaning letters.
        let run = runs.iter().find(|run| run.run.text == *text).unwrap();
        let bbox = crate::restyle::background::expected(run);
        let around = boxes.iter().any(|own| close(*own, bbox));
        assert!(around, "{name}: {boxes:?} {bbox:?}");
    }
}

#[test]
fn it_is_drawn_again_around_text_of_another_style() {
    for source in PAGES {
        let name = String::from_utf8_lossy(source);
        let (mut document, page) = page(source);
        set(&mut document, page, "Hello", Some(YELLOW)).expect(&name);
        for (at, asked) in changes().into_iter().enumerate() {
            if at == 3 {
                // From here on it is not under the CTM of its run.
                shift(&mut document, page, "Hello").unwrap();
            }
            style(&mut document, page, &["Hello"], asked);
            hold(&reopened(&mut document), page, &[("Hello", YELLOW)], &name);
            let text = ["A longer one", "Hi"][at % 2];
            retype(&mut document, page, "Hello", text);
            hold(&reopened(&mut document), page, &[(text, YELLOW)], &name);
            // Faked, as the page has no such face, and back.
            for to in [[true, false, true], [false, true, false], [false; 3]] {
                look(&mut document, page, text, to);
                hold(&reopened(&mut document), page, &[(text, YELLOW)], &name);
            }
            retype(&mut document, page, text, "Hello");
        }

        shift(&mut document, page, "Hello").unwrap();
        set(&mut document, page, "Hello", Some(GREEN)).unwrap();
        let selection = crate::Selection {
            runs: content(&document, page).text_runs,
            ..Default::default()
        };
        // Refused where the text is all there is.
        let _ = crate::restack_selection(&mut document, page, &selection, Restack::ToBack);
        hold(&reopened(&mut document), page, &[("Hello", GREEN)], &name);
        let (mut without, mut empty) = (document.clone(), document.clone());
        set(&mut without, page, "Hello", None).unwrap();
        retype(&mut empty, page, "Hello", "");
        assert!(drawn(&empty, page).is_empty(), "{name}");
        remove(&mut document, page, "Hello");
        assert!(drawn(&without, page).is_empty() && drawn(&document, page).is_empty());
    }
}

#[test]
fn it_grows_with_its_lines_beside_a_neighbour_with_its_own() {
    let own = [("Hello", YELLOW), (" world", GREEN)];
    for asked in changes() {
        for (lines_first, both) in [(false, false), (false, true), (true, false), (true, true)] {
            let (mut document, page) = in_one_stream(lines_first);
            let neighbour = drawn(&document, page)[1];
            let texts = &["Hello", " world"][..1 + usize::from(both)];
            style(&mut document, page, texts, asked);
            hold(&document, page, &own, &format!("{asked:?} {texts:?}"));
            assert!(both || drawn(&document, page)[1] == neighbour);
            let now = content(&document, page);
            let look = text_run_look(&document, page, &now.text_runs[0]);
            assert!(now.paths.len() == 5 && look.unwrap().look == LINED);
        }
    }
}

#[test]
fn the_ones_of_a_paragraph_go_where_its_lines_go() {
    // The boxes are in a stream with no text.
    let text = b"(a longer first line) Tj T* (a shorter one) Tj T* (an end) Tj ET";
    let parts: [&[u8]; 2] = [b"BT /F1 10 Tf 14 TL 100 700 Td", text];
    let (mut document, page) = document_with_streams(&parts, helvetica_resources());
    let [first, second] = ["a longer first line", "a shorter one"];
    let own = [
        (first, YELLOW),
        (second, GREEN),
        ("an end", [0.0, 0.0, 1.0]),
    ];
    for (text, rgb) in own {
        set(&mut document, page, text, Some(rgb)).unwrap();
    }
    for (align, size) in [
        (LineAlign::To(LineAnchor::Right), None),
        (LineAlign::To(LineAnchor::Center), Some(15.0)),
        (LineAlign::Justified, Some(9.0)),
    ] {
        let (align, leading) = (Some(align), None);
        let asked = TextChange {
            size,
            arrange: Some(Arrange { align, leading }),
            ..TextChange::default()
        };
        style(&mut document, page, &own.map(|own| own.0), asked);
        hold(&document, page, &own, &format!("{asked:?}"));
    }
}

/// Bold made by showing the word twice keeps its one box.
#[test]
fn one_that_two_runs_share_is_drawn_again_once() {
    for asked in changes() {
        let (mut document, page) =
            page(b"BT /F1 12 Tf 100 700 Td (Hello) Tj 0.1 0 Td (Hello) Tj ET");
        set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
        style(&mut document, page, &["Hello"], asked);
        hold(&document, page, &[("Hello", YELLOW)], &format!("{asked:?}"));
        let other = content(&document, page).text_runs.remove(1);
        let colour = text_run_background(&document, page, &other);
        assert_eq!(colour, Ok(Some(YELLOW)), "{asked:?}");
        retype(&mut document, page, "Hello", "Hi");
        hold(&document, page, &[("Hi", YELLOW)], "typed again");
        retype(&mut document, page, "Hi", "");
        assert_eq!(drawn(&document, page).len(), 1);
    }
}

/// Text put right over other text with lines: those are not its own.
#[test]
fn the_lines_of_the_text_under_it_stay() {
    let (mut document, page) =
        page(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET BT /F1 12 Tf 100 500 Td (Hello) Tj ET");
    let nth = |document: &Document, at: usize| content(document, page).text_runs.remove(at);
    let (under, over) = (nth(&document, 0), nth(&document, 1));
    for run in [&under, &over] {
        set_text_run_background(&mut document, page, run, Some(GREEN)).unwrap();
    }
    let plain = TextRunLook::default();
    crate::restyle_text_run(&mut document, page, &under, plain, LINED).unwrap();
    crate::move_text_run(&mut document, page, &over, under.bbox).unwrap();

    let was = content(&document, page).paths;
    let texts = [StyledText::single(nth(&document, 1))];
    crate::set_text_style(&mut document, page, &texts, changes()[1]).unwrap();
    let mut now = content(&document, page).paths;
    now.retain(|path| !was.contains(path));
    assert!(now.len() == 1 && close(now[0].bbox, nth(&document, 1).bbox));
}

/// Types the run showing `from` again as `to`.
fn retype(document: &mut Document, page: ObjectId, from: &str, to: &str) {
    let runs = content(document, page).text_runs;
    let run = runs.iter().find(|run| run.text == from).expect("the run");
    crate::replace_text_run(document, page, run, to).unwrap();
}

/// Makes the run showing `text` bold, italic and lined, or not.
fn look(document: &mut Document, page: ObjectId, text: &str, [bold, italic, lined]: [bool; 3]) {
    let (underline, strike) = (lined, lined);
    let to = TextRunLook {
        bold,
        italic,
        underline,
        strike,
    };
    for done in [false, true] {
        let runs = content(document, page).text_runs;
        let run = runs.iter().find(|run| run.text == text).expect("the run");
        match done {
            false => crate::restyle_text_run(document, page, run, to, to).unwrap(),
            true => assert_eq!(text_run_look(document, page, run).unwrap().look, to),
        }
    }
}

/// The bold face on the page is wider than the plain one.
#[test]
fn one_further_along_goes_where_its_text_is_pushed() {
    let mut resources = helvetica_resources();
    let fonts = resources.get_mut(b"Font").unwrap().as_dict_mut().unwrap();
    let mut bold = fonts.get(b"F1").unwrap().as_dict().unwrap().clone();
    bold.set("BaseFont", "Helvetica-Bold");
    fonts.set("F2", bold);
    for (lines_first, both) in [(false, false), (false, true), (true, false), (true, true)] {
        let (document, page) = in_one_stream(lines_first);
        let content = bytes(&document, page);
        let (mut document, page) = document_with_content(&content, resources.clone());
        set(&mut document, page, " world", both.then_some(GREEN)).unwrap();
        let own = &[("Hello", YELLOW), (" world", GREEN)][..1 + usize::from(both)];
        for to in [
            [true, false, true],
            [true, false, false],
            [false, false, true],
        ] {
            look(&mut document, page, "Hello", to);
            hold(&document, page, own, &format!("{to:?}"));
        }
        for (from, to) in [("Hello", "Good morning"), ("Good morning", "Hi")] {
            retype(&mut document, page, from, to);
            hold(&document, page, &[&[(to, YELLOW)], &own[1..]].concat(), to);
        }
        let first = drawn(&document, page)[0];
        retype(&mut document, page, " world", " word");
        assert_eq!(drawn(&document, page)[0], first);
    }
}

/// Holds the only box to go from the first of `texts` to the last, and each to
/// have it.
fn around_all(document: &Document, page: ObjectId, texts: &[&str]) {
    let [own] = drawn(document, page).try_into().expect("one box");
    let runs = content(document, page).text_runs;
    let of = |text: &str| runs.iter().find(|run| run.text == text).unwrap().bbox;
    let (first, last) = (of(texts[0]), of(texts[texts.len() - 1]));
    let width = last.x + last.width - first.x;
    assert!(close(own, Rect { width, ..first }), "{texts:?} {own:?}");
    let has = |text: &&str| background(document, page, text) == Some(YELLOW);
    assert!(texts.iter().all(has) && !has(&" world"), "{texts:?}");
}

/// Typed again with a letter its font lacks, a text is three runs over one box.
#[test]
fn the_runs_of_one_text_share_it() {
    let pieces = ["S", "í", ", hi"];
    let font = dictionary! { "Subtype" => "Type1", "BaseFont" => "ABCDEF+Helvetica" };
    let resources = dictionary! { "Font" => dictionary! { "F1" => font } };
    let (mut document, page) = document_with_content(HELLO, resources);
    set(&mut document, page, "Hello", Some(YELLOW)).unwrap();
    retype(&mut document, page, "Hello", &pieces.concat());
    around_all(&document, page, &pieces);
    for (at, to) in [(0, "As"), (1, "aa"), (2, "b")] {
        let (mut document, mut texts) = (document.clone(), pieces);
        retype(&mut document, page, pieces[at], to);
        texts[at] = to;
        around_all(&document, page, &texts);
        look(&mut document, page, texts[1], [true, false, false]);
        around_all(&document, page, &texts);
        // All go to the front, or the box would hide the others.
        let runs = vec![content(&document, page).text_runs.remove(1)];
        let selection = crate::Selection {
            runs,
            ..Default::default()
        };
        crate::restack_selection(&mut document, page, &selection, Restack::ToFront).unwrap();
        style(&mut document, page, &texts, changes()[1]);
        around_all(&document, page, &texts);
    }
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        let (mut left, mut moved) = (document.clone(), document.clone());
        let mut texts = pieces.to_vec();
        for (text, boxes) in order.map(|at| pieces[at]).into_iter().zip([2, 3, 3]) {
            // Each takes a box of its own along.
            let to = shift(&mut moved, page, text).unwrap();
            let now = drawn(&moved, page);
            assert!(now.len() == boxes && now.iter().any(|own| close(*own, to)));
            remove(&mut left, page, text);
            texts.retain(|own| *own != text);
            match texts.is_empty() {
                true => assert!(drawn(&left, page).is_empty()),
                false => around_all(&left, page, &texts),
            }
        }
    }
}

#[test]
fn a_composite_run_takes_it_to_the_inserted_font() {
    let font = dictionary! { "Subtype" => "Type0", "BaseFont" => "AAAAAA+Noto" };
    let resources = dictionary! { "Font" => dictionary! { "F1" => font } };
    let (mut document, page) = document_with_content(HELLO, resources);
    let run = content(&document, page).text_runs.remove(0);
    set_text_run_background(&mut document, page, &run, Some(YELLOW)).unwrap();
    crate::replace_text_run_with_inserted_font(&mut document, page, &run, "Alberto").unwrap();
    hold(&document, page, &[("Alberto", YELLOW)], "composite");
}
