//! The background of a run of page text (#1075), checked where being behind
//! it shows: pdfium's raster, before and after.

mod editing_session;

use editing_session::{close, raster, rect, Session};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_document::{
    Command, PageContent, PageId, PathItem, Rect, Restack, StyledText, TextRunLook,
};
use pdf_edit::{BackgroundRefusal, EditError, Selection};

const YELLOW: [f64; 3] = [1.0, 1.0, 0.0];

/// A 300×300 page with Helvetica as `/F1`.
fn page(content: &str) -> Document {
    page_drawing(content, "")
}

/// The same with `form` as `/Fm0`, and what either may need to paint oddly:
/// a black shading, a picture nothing is seen of and a faint state.
fn page_drawing(content: &str, form: &str) -> Document {
    let mut document = Document::with_version("1.7");
    let pages = document.new_object_id();
    // `%` ends a content stream of the page.
    let streams = (content.split('%')).map(|part| Stream::new(dictionary! {}, part.into()));
    let content: Vec<Object> = streams.map(|own| document.add_object(own).into()).collect();
    let font = dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    };
    let mut slanted = font.clone();
    slanted.set("BaseFont", "Helvetica-Oblique");
    let mut flat = font.clone();
    flat.extend(&dictionary! { "FirstChar" => 95, "LastChar" => 95, "Widths" => vec![0.into()] });
    let sample = |document: &mut Document, mask: Option<Object>| {
        let mut picture = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        };
        if let Some(mask) = mask {
            picture.set("SMask", mask);
        }
        document.add_object(Stream::new(picture, vec![0]))
    };
    let mask = sample(&mut document, None);
    let clear = sample(&mut document, Some(mask.into()));
    let black = dictionary! {
        "FunctionType" => 2, "N" => 1, "Domain" => vec![0.into(), 1.into()],
        "C0" => vec![0.into()], "C1" => vec![0.into()],
    };
    let shading = dictionary! {
        "ShadingType" => 2, "ColorSpace" => "DeviceGray", "Function" => black,
        "Coords" => vec![0.into(), 0.into(), 300.into(), 0.into()],
    };
    let mut resources = dictionary! {
        "Font" => dictionary! { "F1" => font, "Slanted" => slanted, "Flat" => flat },
        "Shading" => dictionary! { "Sh0" => shading },
        "ExtGState" => dictionary! {
            "Faint" => dictionary! { "ca" => 0.2 }, "Solid" => dictionary! { "ca" => 1 },
            "Wide" => dictionary! { "LW" => 20 }, "Gone" => dictionary! { "ca" => 0 },
            "Nearly" => dictionary! { "ca" => 0.01 }, "NoLine" => dictionary! { "CA" => 0 },
            "Masked" => dictionary! { "SMask" => dictionary! { "S" => "Alpha" } },
        },
    };
    let form = Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "Resources" => resources.clone(),
            "BBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
        },
        form.as_bytes().to_vec(),
    );
    let form = document.add_object(form);
    resources.set("XObject", dictionary! { "Fm0" => form, "Clear" => clear });
    let forms = resources.get_mut(b"XObject").unwrap().as_dict_mut();
    forms.unwrap().set([0xff], form);
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
        "Resources" => resources,
    });
    let tree = dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] };
    document.objects.insert(pages, Object::Dictionary(tree));
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    document.trailer.set("Root", catalog);
    document
}

fn pixels(document: &Document) -> Vec<[u8; 3]> {
    let mut bytes = Vec::new();
    document.clone().save_to(&mut bytes).unwrap();
    let (width, height, pixels) = raster(bytes, 0);
    assert_eq!((width, height), (300, 300));
    pixels.chunks(4).map(|at| [at[0], at[1], at[2]]).collect()
}

fn give(document: &mut Document, text: &str) {
    try_to_give(document, text).unwrap();
}

fn try_to_give(document: &mut Document, text: &str) -> Result<(), EditError> {
    let page = document.get_pages()[&1];
    let runs = pdf_edit::read_page_object_content(document, page, PageId(0)).unwrap();
    let run = runs.text_runs.iter().find(|run| run.text == text).unwrap();
    pdf_edit::set_text_run_background(document, page, run, Some(YELLOW))
}

/// Gives the run "HI" of `content` a yellow background and holds every pixel
/// to what it was: ink stays ink, and white is yellow in `inside` (left,
/// bottom, right, top) and stays white out of it, a pixel of edge aside.
fn check(content: &str, inside: [f64; 4]) {
    let mut document = page(content);
    let before = pixels(&document);
    give(&mut document, "HI");
    let after = pixels(&document);

    let [left, bottom, right, top] = inside;
    let paper = before[(300 - (bottom + top) as usize / 2) * 300 + left as usize + 1];
    let (mut ink, mut colour) = (0, 0);
    for (index, (was, is)) in before.iter().zip(&after).enumerate() {
        let (x, y) = ((index % 300) as f64 + 0.5, 299.5 - (index / 300) as f64);
        let within = |by: f64| x > left + by && x < right - by && y > bottom + by && y < top - by;
        let at = format!("{content}: ({x}, {y}) was {was:?} and is {is:?}");
        if was.iter().all(|channel| *channel < 40) {
            assert!(is.iter().all(|channel| *channel < 90), "{at}");
            ink += usize::from(within(1.0));
        } else if *was == paper && within(1.0) {
            assert!(is[0] > 240 && is[1] > 240 && is[2] < 15, "{at}");
            colour += 1;
        } else if !within(-1.0) {
            assert_eq!(was, is, "{at}");
        }
    }
    assert!(ink > 40 && colour > 100, "{content}: {ink} and {colour}");
}

/// "HI" at 40 points is 40 high and 0.722 + 0.278 ems long.
const TEXT: &str = "BT /F1 40 Tf 100 150 Td (HI) Tj ET";
const BOX: [f64; 4] = [100.0, 140.0, 140.0, 180.0];

#[test]
fn it_is_behind_the_letters_and_around_them() {
    check(TEXT, BOX);
}

#[test]
fn it_is_over_what_is_painted_before_the_text() {
    check(&format!("1 g 0 0 300 300 re f 0 g {TEXT}"), BOX);
    let marked = format!("1 g 0 0 300 300 re f 0 g /P <</MCID 0>> BDC {TEXT} EMC");
    check(&marked, BOX);
}

#[test]
fn it_is_under_the_text_beside_it_in_the_same_object() {
    let close = "BT /F1 40 Tf 60 178 Td (OO) Tj 0 -28 Td (HI) Tj ( I) Tj ET";
    check(close, [60.0, 140.0, 100.0, 180.0]);
}

#[test]
fn it_turns_and_grows_with_its_text() {
    let turned = "2 0 0 2 0 0 cm BT /F1 20 Tf 0 1 -1 0 75 50 Tm (HI) Tj ET";
    check(turned, [120.0, 100.0, 160.0, 140.0]);
}

/// The place is before the marked content, out of the clip: it is repeated.
#[test]
fn it_stays_in_the_clip_of_its_text() {
    let clipped = format!("/P BMC q 0 0 125 170 re W n {TEXT} Q EMC");
    check(&clipped, [100.0, 140.0, 125.0, 170.0]);
}

#[test]
fn it_hides_no_ink_painted_before_its_text() {
    let above = "BT /F1 40 Tf 100 178 Td (gjpq) Tj ET";
    for ink in ["100 145 40 2 re f", "2 w 100 146 m 140 146 l S", above] {
        for backdrop in [
            "1 g 0 0 300 300 re f 0 g",
            "0.8 g 90 135 80 50 re f 0 g",
            "0.8 g 100 141.5 40 40 re f 0 g",
            "q 80 0 0 50 90 135 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID zzz EI Q",
        ] {
            check(&format!("{backdrop} {ink} {TEXT}"), BOX);
        }
        let elsewhere = "q 9 9 9 9 re W n 1 g 0 0 300 300 re f Q";
        check(&format!("{ink} {elsewhere} {TEXT}"), BOX);
    }
}

#[test]
fn tight_lines_with_one_each_keep_their_letters() {
    let (upper, lower) = (TEXT.replace("150", "166").replace("HI", "gj"), TEXT);
    for content in [format!("{upper} {lower}"), format!("{lower} {upper}")] {
        for (first, second) in [("HI", "gj"), ("gj", "HI")] {
            let mut document = page(&content);
            let before = pixels(&document);
            give(&mut document, first);
            give(&mut document, second);
            let mut both = before.iter().zip(pixels(&document));
            let kept = both.all(|(was, is)| was[0] >= 40 || is[0] <= 60);
            assert!(kept, "{content} {first}");
        }
    }
}

/// A rule under the text, one typed as underscores, and a page-wide white.
const RULE: &str = "0 g 100 145 40 2 re f";
const TYPED: &str = "0 g BT /F1 40 Tf 95 152 Td (___) Tj ET";
const WHITE: &str = "1 g 0 0 300 300 re f 0 g";

/// The run "HI" painted by the page on `/Fm0` or on what else `under` paints
/// either gets a background that is seen and hides no ink (`given`), or it is
/// refused and nothing changes.
fn hold(under: &str, form: &str, given: bool) {
    let mut document = page_drawing(&format!("q {under} Q 0 g {TEXT}"), form);
    let (before, objects) = (pixels(&document), document.objects.clone());
    let done = try_to_give(&mut document, "HI");
    let after = pixels(&document);
    let name = format!("{under} | {form}: {done:?}");
    let lost = (before.iter().zip(&after)).filter(|(was, is)| was[0] < 110 && is[0] > 200);
    assert_eq!(lost.count(), 0, "ink lost, {name}");
    if given {
        assert_eq!(done, Ok(()), "{name}");
        let seen = after.iter().filter(|at| at[0] > 240 && at[2] < 15);
        assert!(seen.count() > 600, "{name}");
    } else {
        let refusal = EditError::BackgroundRefused(BackgroundRefusal::Covered);
        assert_eq!(done, Err(refusal), "{name}");
        assert_eq!(document.objects, objects, "{name}");
    }
}

#[test]
fn a_form_under_the_text_keeps_its_ink() {
    let picture = "q 300 0 0 300 0 0 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID zzz EI Q";
    for (form, given) in [
        (format!("{WHITE} {TYPED}"), false),
        (format!("{picture} {TYPED}"), false),
        (format!("{WHITE} {RULE}"), false),
        (format!("{WHITE} 2 w 100 146 m 140 146 l S"), false),
        // Nothing of it covers the box, so that can go under it all.
        (format!("1 g 0 0 9 9 re f {TYPED}"), true),
        (TYPED.to_string(), true),
        // Its ink is elsewhere.
        (WHITE.to_string(), true),
        (
            format!("{WHITE} 20 20 90 9 re f BT /F1 20 Tf 20 250 Td (Letter) Tj ET"),
            true,
        ),
        // A rule made by clipping, and one made by shading.
        (
            "q 100 145 40 2 re W n 0 0 300 300 re f Q".to_string(),
            false,
        ),
        ("q 100 145 40 2 re W n /Sh0 sh Q".to_string(), false),
    ] {
        hold("/Fm0 Do", &form, given);
        hold("/#ff Do", &form, given);
    }
    // A form hides ink painted before it only where that is certain.
    hold(&format!("{RULE} /Fm0 Do"), WHITE, true);
    hold(
        &format!("{RULE} /Fm0 Do"),
        "/Faint gs 1 g 0 0 300 300 re f",
        false,
    );
    hold(&format!("{RULE} /Faint gs /Fm0 Do"), WHITE, false);
    hold(&format!("{RULE} 0 0 300 144 re W n /Fm0 Do"), WHITE, true);
}

#[test]
fn ink_a_backdrop_leaves_to_be_seen_is_kept() {
    let strip = "0 g 95 177 60 2 re f 0.8 g 90 135 80";
    hold(&format!("{strip} 41.5 re f"), "", false);
    hold(&format!("{strip} 50 re f"), "", true);
    // A word before a highlight, and the line above it, are not under it.
    let words = "0 g BT /F1 40 Tf 28 150 Td (HO ) Tj 72 48 Td (gj) Tj ET";
    hold(
        &format!("{WHITE} {words} 0.8 g 100 141.5 40 40 re f"),
        "",
        true,
    );
    for over in [
        "1 g 90 130 80 60 re 92 132 76 56 re f*",
        "1 g 90 130 m 170 130 l 90 190 l f",
        "/Pattern cs /None scn 0 0 300 300 re f",
        "/Faint gs 1 g 0 0 300 300 re f",
        "/OC /Layer BDC 1 g 0 0 300 300 re f EMC",
        "90 130 m 170 130 l 90 190 l h W n 1 g 0 0 300 300 re f",
        "300 0 0 300 0 0 cm /Clear Do",
        "300 0 0 300 0 0 cm BI /W 1 /H 1 /IM true /D [1 0] ID z EI",
        "0 0 300 144 re W n /Sh0 sh",
    ] {
        hold(&format!("{RULE} {over}"), "", over.ends_with("sh"));
    }
}

#[test]
fn a_line_counts_with_its_width() {
    hold("6 w 100 138 m 140 138 l S", "", true);
    hold(&format!("{WHITE} 6 w 100 138 m 140 138 l S"), "", true);
    hold("6 w 60 97 160 40 re S", "", true);
    // Wide enough to hide the colour.
    hold("0.8 G 50 w 90 160 m 180 160 l S", "", false);
    // Two cells side by side in one border, as a table has them.
    let cells = "0.8 g 90 135 55 50 re f 0.9 g 145 135 55 50 re f 1 w 90 135 110 50 re S";
    hold(&format!("{WHITE} {cells}"), "", true);
    // The border of a cell does not touch its text; a tight one does.
    hold("0.8 g 2 w 80 125 90 70 re B", "", true);
    hold("0.8 g 2 w 99.5 139.5 41 41 re B", "", false);
}

/// What the page paints and the parser lists as no item of it.
#[test]
fn paths_that_are_no_item_count_as_the_others() {
    for rule in [
        "100 145 40 2 re 0 g f",
        "100 145 40 2 re 3 w /Solid gs f",
        "q 100 145 40 2 re W f Q",
        "9 9 m 0 g 100 145 40 2 re 0 g f",
        "BT /None 40 Tf 95 152 Td (___) Tj ET",
    ] {
        let placed = !rule.contains("None");
        hold(&format!("{WHITE} {rule}"), "", placed);
        hold("/Fm0 Do", rule, placed);
        hold("/Fm0 Do", &format!("{WHITE} {rule}"), false);
    }
    hold(&format!("{WHITE} 100 145 40 2 re % f"), "", true);
    hold("100 5 40 2 re 1 0 0 1 0 140 cm f", "", false);
    // Operands in one stream and their operator in the next.
    hold("0 g 100 145 40 2 % re f", "", false);
    hold("0 g BT /F1 40 Tf 95 152 Td (___) % Tj ET", "", false);
    hold("/Lost Do", "", false);
    hold("/Clear Do", "", true);
    // A row over the edge of the line above: the colour goes over it.
    let above = "0 g BT /F1 40 Tf 100 190 Td (gj) Tj ET";
    for row in ["90 135 80 50 re 0.8 g f", "0.8 g 90 135 80 50 re W f"] {
        hold(&format!("{above} {row}"), "", true);
        hold(&format!("{above} /Fm0 Do"), row, !row.contains('W'));
    }
}

/// Of the two runs "HI" the first, in what `under` leaves in force.
#[test]
fn the_colour_is_seen_in_full() {
    let reset = TEXT.replace("BT", "BT /Solid gs");
    for (content, given) in [
        (format!("{WHITE} /Faint gs {reset}"), true),
        (format!("{WHITE} /Faint gs {TEXT}"), true),
        (format!("/Faint gs /Solid gs {WHITE} {TEXT}"), true),
        (format!("/Faint gs {WHITE} {reset}"), false),
        (format!("{TEXT} {SCAN}"), false),
        (format!("{TEXT} {WHITE}"), false),
        (format!("{TEXT} 1 g 90 135 20 50 re f"), true),
        (format!("{TEXT} 300 0 0 300 0 0 cm /Clear Do"), true),
    ] {
        hold(&format!("Q {content} q"), "", given);
    }
}

#[test]
fn ink_counts_as_far_as_it_reaches() {
    for ink in [
        "/Wide gs 100 132 m 140 132 l S",
        "BT /Flat 40 Tf 85 152 Td (_) Tj ET",
        "BT /F1 40 Tf 60 152 Td [(___) 1668 (_)] TJ ET",
        "BT /Slanted 40 Tf 88.88 150 Td (f) Tj ET",
    ] {
        hold(&format!("{WHITE} {ink}"), "", true);
        hold("/Fm0 Do", &format!("{WHITE} {ink}"), false);
    }
}

/// A picture with black in it over the page, as a scan has its words.
const SCAN: &str = "q 300 0 0 300 0 0 cm BI /W 8 /H 1 /CS /G /BPC 1 ID U EI Q";

#[test]
fn text_nobody_sees_is_refused() {
    let mode = |states: &str, mode| format!("{states} {}", TEXT.replace("BT", mode));
    for (text, seen) in [
        (format!("/Gone gs {TEXT}"), false),
        (mode("/P BMC", "/Gone gs BT") + " EMC", false),
        (mode("", "BT /Gone gs"), false),
        (mode("/Gone gs", "BT") + " /Solid gs", false),
        (mode("/Gone gs", "BT /Solid gs"), true),
        (format!("/Nearly gs {TEXT}"), false),
        (format!("/Faint gs {TEXT}"), true),
        (format!("/Masked gs {TEXT}"), false),
        (mode("/NoLine gs", "BT 1 Tr"), false),
        (mode("/Gone gs", "BT 1 Tr"), true),
        (mode("/Gone gs", "BT 2 Tr"), true),
        (mode("/Gone gs /NoLine gs", "BT 2 Tr"), false),
    ] {
        let mut document = page(&format!("{SCAN} {text}"));
        let before = document.objects.clone();
        let refusal = EditError::BackgroundRefused(BackgroundRefusal::Invisible);
        let expected = if seen { Ok(()) } else { Err(refusal) };
        assert_eq!(try_to_give(&mut document, "HI"), expected, "{text}");
        assert_eq!(document.objects == before, !seen, "{text}");
    }
}

/// Red over the left of the box, painted after the text.
const STRIP: &str = "1 0 0 rg 90 135 20 50 re f";

/// Restacks "HI" of `text`, under [`STRIP`] and with a background, every way.
/// In `inside` the page shows the text as it is without the strip, or the
/// strip over it.
fn restack(text: &str, inside: [f64; 4]) {
    let mut plain = page(text.trim_start_matches(RULE));
    give(&mut plain, "HI");
    let plain = pixels(&plain);
    let mut document = page(&format!("{text} {STRIP}"));
    give(&mut document, "HI");

    let [left, bottom, right, top] = inside;
    let hold = |document: &Document, over: bool, name: &str| {
        let (mut ink, mut colour) = (0, 0);
        for (index, (is, alone)) in pixels(document).iter().zip(&plain).enumerate() {
            let (x, y) = ((index % 300) as f64 + 0.5, 299.5 - (index / 300) as f64);
            let edge = x < left + 1.0 || x > right - 1.0 || (x - 110.0).abs() < 1.0;
            if edge || y < bottom + 1.0 || y > top - 1.0 {
                continue;
            }
            let hidden = x < 110.0 && !over;
            let expected = if hidden { &[255, 0, 0] } else { alone };
            assert_eq!(is, expected, "{text} {name}: ({x}, {y})");
            ink += usize::from(x < 110.0 && is[0] < 40);
            colour += usize::from(x < 110.0 && is[0] > 240 && is[1] > 240 && is[2] < 15);
        }
        assert_eq!(ink > 10 && colour > 30, over, "{name}: {ink} and {colour}");
    };
    hold(&document, false, "as it was");
    for (to, over) in [
        (Restack::Forward, true),
        (Restack::Backward, false),
        (Restack::ToFront, true),
        (Restack::ToBack, false),
    ] {
        restack_all(&mut document, to);
        hold(&document, over, &format!("{to:?}"));
    }
}

#[test]
fn it_is_restacked_with_its_text() {
    restack(TEXT, BOX);
}

/// The rule keeps the box out of the clip, which the box then has of its own.
#[test]
fn it_is_restacked_in_the_clip_of_its_text() {
    let clipped = format!("{RULE} q 0 0 125 170 re W n {TEXT} Q");
    restack(&clipped, [100.0, 148.0, 140.0, 170.0]);
}

/// What is painted in full under a faint state stays so where that is left.
#[test]
fn it_is_restacked_with_the_state_it_was_painted_in() {
    let yellow = |document: &Document| {
        let all = pixels(document).into_iter();
        all.filter(|at| *at == [255, 255, 0]).count()
    };
    let mut plain = page(TEXT);
    give(&mut plain, "HI");
    assert!(yellow(&plain) > 600);
    for to in [Restack::ToFront, Restack::Forward] {
        let mut document = page(&format!("/Faint gs q /Solid gs {TEXT} Q {STRIP}"));
        give(&mut document, "HI");
        restack_all(&mut document, to);
        assert_eq!(yellow(&document), yellow(&plain), "{to:?}");
    }
}

/// Restacks all the text of the page.
fn restack_all(document: &mut Document, to: Restack) {
    let page = document.get_pages()[&1];
    let content = pdf_edit::read_page_object_content(document, page, PageId(0)).unwrap();
    let selection = Selection {
        runs: content.text_runs,
        ..Selection::default()
    };
    pdf_edit::restack_selection(document, page, &selection, to).unwrap();
}

/// "HI" with a background and both lines, moved out of its clip onto what the
/// page paints after it: all of it is seen there, and nothing where it was.
#[test]
fn it_is_moved_onto_what_is_there_with_its_lines() {
    let dress = |document: &mut Document, lined: bool| {
        give(document, "HI");
        let page = document.get_pages()[&1];
        let content = pdf_edit::read_page_object_content(document, page, PageId(0)).unwrap();
        let (run, plain) = (&content.text_runs[0], TextRunLook::default());
        let look = TextRunLook {
            underline: lined,
            strike: lined,
            ..plain
        };
        pdf_edit::restyle_text_run(document, page, run, plain, look).unwrap();
        (page, run.clone())
    };
    let alone = [false, true].map(|lined| {
        let mut alone = page(&TEXT.replace("100 150", "40 230"));
        dress(&mut alone, lined);
        pixels(&alone)
    });
    let at = |x: usize, y: usize| alone[1][(299 - y) * 300 + x];
    // The underline, and the strike between the letters.
    assert!(at(69, 225)[0] < 40 && at(69, 241)[0] < 40 && at(69, 250) == [255, 255, 0]);

    let clip = "q 95 135 50 50 re W n";
    let picture = SCAN.replace("300 0 0 300 0 0", "60 0 0 60 20 210");
    for under in ["1 0 0 rg 30 210 30 60 re f", &picture] {
        for (before, after) in [
            (clip, "Q"),
            ("/Faint gs q /Solid gs", "Q"),
            ("2 0 0 2 0 0 cm 0.5 0 0 0.5 0 0 cm", "0.5 0 0 0.5 0 0 cm"),
        ] {
            // A line is as faint as the page leaves it, when it is drawn.
            let lined = !before.contains("Faint");
            let name = format!("{before} {after} {under}");
            let mut document = page(&format!("{before} {TEXT} {after} {under}"));
            let (page_object, run) = dress(&mut document, lined);
            let to = Rect {
                x: 40.0,
                y: 220.0,
                ..run.bbox
            };
            pdf_edit::move_text_run(&mut document, page_object, &run, to).unwrap();
            let without = pixels(&page(&format!("{before} {after} {under}")));
            for (index, is) in pixels(&document).iter().enumerate() {
                let (x, y) = (index % 300, 299 - index / 300);
                let inside = (40..80).contains(&x) && (220..260).contains(&y);
                let expected = if inside {
                    &alone[usize::from(lined)]
                } else {
                    &without
                };
                assert_eq!(*is, expected[index], "{name}: ({x}, {y})");
            }
        }
    }
}

/// `content` with a colour of its own for each of its first runs, and both lines
/// for the first `lined` of them.
fn dressed(content: &str, colours: &[[f64; 3]], lined: usize) -> Document {
    let mut document = page(content);
    let (page, plain) = (document.get_pages()[&1], TextRunLook::default());
    for (index, rgb) in colours.iter().enumerate() {
        let run = read(&document).text_runs.remove(index);
        pdf_edit::set_text_run_background(&mut document, page, &run, Some(*rgb)).unwrap();
        let mut look = plain;
        (look.underline, look.strike) = (index < lined, index < lined);
        pdf_edit::restyle_text_run(&mut document, page, &run, plain, look).unwrap();
    }
    document
}

fn read(document: &Document) -> PageContent {
    pdf_edit::read_page_object_content(document, document.get_pages()[&1], PageId(0)).unwrap()
}

/// All the text of the page but the first `but` runs, with its boxes and lines
/// named too or not.
fn picked(document: &Document, but: usize, boxes: bool, lines: bool) -> Selection {
    let mut all = read(document);
    let runs = all.text_runs.split_off(but);
    let is_box = |path: &PathItem| runs.iter().any(|run| close(run.bbox, path.bbox));
    (all.paths).retain(|path| path.bbox.height < 5.0 && lines || boxes && is_box(path));
    let mut own = Selection::default();
    (own.runs, own.paths) = (runs, all.paths);
    own
}

/// `document` saved with `edit` in its queue, which is not shown repainted yet.
fn saved(document: &Document, edit: Option<Command>) -> Document {
    let mut session = opened(document);
    session.try_record(edit.unwrap()).unwrap();
    Document::load_mem(&session.save()).unwrap()
}

fn opened(document: &Document) -> Session {
    let mut bytes = Vec::new();
    document.clone().save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

/// Each word goes where the next one was, or not as far, and is seen as if
/// written there, whatever is named with the text and in which order.
#[test]
fn words_are_moved_with_what_each_has() {
    let (words, down) = (["12", "34", "56"], (0.0, -40.0));
    let pages = [(words, down), (["12"; 3], down), (words, (50.0, 0.0))];
    let colours = [YELLOW, [0.0, 1.0, 0.0], [1.0, 0.0, 1.0]];
    for case in 0..45 {
        let (words, step) = pages[case % 3];
        let (boxed, lined) = [(3, 1), (3, 3), (1, 1)][case / 3 % 3];
        let far = [1.0, -1.0, 0.625, -0.625, 0.01][case / 9];
        let by = (step.0 * far, step.1 * far);
        // Where the last row goes there is a shape, and its clip ends.
        let [clip, end, over] = match far == 1.0 {
            true => ["q 50 55 155 130 re W n ", "Q ", "0.5 g 50 15 80 45 re f "],
            false => [""; 3],
        };
        let dressed = |before: &str, by: (f64, f64), after: &str| {
            let word = |at: usize| {
                let (x, y) = (60.0 + step.0 * at as f64, 150.0 + step.1 * at as f64);
                let (x, y, rgb) = (x + by.0, y + by.1, ["1 0 0", "0 0 1", "0 1 1"][at]);
                format!("{rgb} rg BT /F1 40 Tf {x} {y} Td ({}) Tj ET ", words[at])
            };
            let content = before.to_string() + &[0, 1, 2].map(word).concat() + after;
            dressed(&content, &colours[..boxed], lined)
        };
        let seen = |document: &Document| (read(document).paths.len(), pixels(document));
        let before = dressed(clip, (0.0, 0.0), &format!("{end}{over}"));
        let expected = seen(&dressed(over, by, ""));
        for named in 0..8 {
            let mut selection = picked(&before, 0, named & 1 != 0, named & 2 != 0);
            if named & 4 != 0 {
                selection.runs.reverse();
                selection.paths.reverse();
            } else if words[0] == words[1] && far == 1.0 {
                // Refused with no background too: it is put where its equal is.
                continue;
            }
            let edit = pdf_edit::move_selection(&selection, by.0, by.1);
            let name = format!("{words:?} {by:?} {boxed} {lined} {named}");
            assert!(seen(&saved(&before, edit)) == expected, "{name}");
        }
    }
}

/// Text put right over other text leaves it what it has, which is as long as
/// that one was before it was typed again.
#[test]
fn it_is_moved_onto_other_text_that_keeps_its_own() {
    let content = format!("BT /F1 40 Tf 40 230 Td (HI) Tj ET {TEXT}");
    for case in 0..9 {
        let word = ["NO", "HIGH", "H"][case / 3];
        let (boxed, lined) = [(1, 1), (2, 1), (2, 2)][case % 3];
        let mut before = dressed(&content, &[YELLOW; 2][..boxed], lined);
        let (page, other) = (before.get_pages()[&1], read(&before).text_runs.remove(0));
        pdf_edit::replace_text_run(&mut before, page, &other, word).unwrap();
        let selection = picked(&before, 1, false, false);
        let after = saved(&before, pdf_edit::move_selection(&selection, -60.0, 80.0));
        // The same and as far down: what comes with the text is over it.
        let (had, has) = (up(&before), up(&after));
        assert!(has.starts_with(&had), "{word} {boxed} {lined}");
        assert_eq!(has.len(), boxed + 2 * lined, "{word}");
    }
}

fn up(document: &Document) -> Vec<Rect> {
    let paths = read(document).paths.into_iter().map(|path| path.bbox);
    paths.filter(|bbox| bbox.y > 200.0).collect()
}

/// Of two runs in one place, each is left with the box and the lines.
#[test]
fn twins_part_with_all_they_shared() {
    let before = dressed(&TEXT.replace("ET", "0.3 0 Td (HI) Tj ET"), &[YELLOW], 1);
    for first in [0, 1] {
        let (mut after, mut selection) = (before.clone(), picked(&before, 0, true, true));
        selection.runs.swap(0, first);
        for (run, moved) in selection.runs.iter().zip([3, 6]) {
            let mut one = picked(&after, 0, true, true);
            one.runs.retain(|own| close(own.bbox, run.bbox));
            after = saved(&after, pdf_edit::move_selection(&one, -60.0, 80.0));
            assert_eq!((read(&after).paths.len(), up(&after).len()), (6, moved));
        }
    }
}

/// It can be sent elsewhere then, in the queue and once that is written.
#[test]
fn what_went_with_its_text_is_found_where_it_is_now() {
    let before = dressed(TEXT, &[YELLOW], 1);
    let edit = pdf_edit::move_selection(&picked(&before, 0, true, true), -60.0, 80.0);
    for (written, index) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
        let mut session = opened(&before);
        session.try_record(edit.clone().unwrap()).unwrap();
        let mut wanted = session.read().paths;
        let item = wanted[index].clone();
        let to = rect(200.0, 20.0, item.bbox.width, item.bbox.height);
        wanted[index].bbox = to;
        match written {
            true => session.record_after_checkpoint(Command::MovePath { item, to }),
            false => session.try_record(Command::MovePath { item, to }).unwrap(),
        }
        let after = read(&Document::load_mem(&session.save()).unwrap()).paths;
        let is_there = |own: &PathItem| after.iter().any(|path| close(path.bbox, own.bbox));
        assert!(after.len() == 3 && wanted.iter().all(is_there), "{index}");
    }
}

/// After each style of a queue, and each undone, the page is as if written so,
/// box and lines too, but for a rule that the bigger box covers.
#[test]
fn it_is_around_text_of_another_style_and_comes_back() {
    check(&TEXT.replace("40", "60"), [100.0, 135.0, 160.0, 195.0]);
    check(&TEXT.replace("40", "36"), [100.0, 141.0, 136.0, 177.0]);
    let red = Some([1.0, 0.0, 0.0]);
    let page = |size: f64, fill: Option<[f64; 3]>| {
        let rule = ["0.5 g 100 136 9 3 re f", ""][usize::from(size > 40.0)];
        let text = TEXT.replace("40", &size.to_string());
        let fill = ["0 g", "1 0 0 rg"][usize::from(fill.is_some())];
        dressed(&format!("{rule} {fill} {text}"), &[YELLOW], 1)
    };
    let mut session = opened(&page(40.0, None));
    let hold = |session: &Session, (size, fill)| {
        let saved = Document::load_mem(&session.save()).unwrap();
        assert_eq!(read(&saved).paths.len(), 4);
        assert!(pixels(&saved) == pixels(&page(size, fill)), "{size}");
    };
    let styles = [(40.0, None), (60.0, None), (60.0, red), (36.0, red)];
    for (at, (size, fill)) in styles.into_iter().enumerate().skip(1) {
        session.record(Command::SetTextStyle {
            texts: vec![StyledText::single(session.read().text_runs.remove(0))],
            family: None,
            size: Some(size).filter(|size| *size != styles[at - 1].0),
            fill: fill.filter(|_| styles[at - 1].1.is_none()),
            letter_spacing: None,
            arrange: None,
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        });
        hold(&session, (size, fill));
    }
    for was in styles.into_iter().rev().skip(1) {
        session.undo();
        hold(&session, was);
    }
}

/// Typed again, longer and shorter, it is as [`it_is_behind_the_letters_and_around_them`]
/// has it: behind every letter and nowhere else.
#[test]
fn it_is_around_text_typed_again() {
    let written = pixels(&dressed(TEXT, &[YELLOW], 0));
    for was in ["I", "HIGH"] {
        let mut document = dressed(&TEXT.replace("HI", was), &[YELLOW], 0);
        let (page, run) = (
            document.get_pages()[&1],
            read(&document).text_runs.remove(0),
        );
        pdf_edit::replace_text_run(&mut document, page, &run, "HI").unwrap();
        assert!(pixels(&document) == written, "{was}");
    }
}
