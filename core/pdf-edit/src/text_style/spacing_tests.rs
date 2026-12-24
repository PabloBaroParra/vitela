//! The space between the letters of a text (#970).

use super::tests::{baseline, near, same, Sheet};
use super::*;
use crate::fixture::helvetica_resources;
use lopdf::{dictionary, Object, Stream};
use pdf_document::{LineAnchor, Rect, TextRunLook};

fn spaced(points: f64) -> TextChange {
    TextChange {
        letter_spacing: Some(points),
        ..TextChange::default()
    }
}

fn sized(points: f64) -> TextChange {
    TextChange {
        size: Some(points),
        ..TextChange::default()
    }
}

impl Sheet {
    fn change(&mut self, texts: &[StyledText], change: TextChange) -> Result<(), EditError> {
        set_text_style(&mut self.document, self.page, texts, change)
    }

    fn change_run(&mut self, text: &str, change: TextChange) {
        let text = StyledText::single(self.run(text));
        self.change(&[text], change).expect("the text takes it");
    }

    fn letter_spacing(&self, text: &str) -> f64 {
        let runs = [self.run(text)];
        let offers = text_style_offer(&self.document, self.page, &runs).expect("the run is there");
        offers[0].letter_spacing
    }

    fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.document.clone().save_to(&mut bytes).unwrap();
        bytes
    }
}

/// A page with a composite font `/F0`, whose codes 1, 2 and 3 are A, B and a
/// space, 700, 300 and 250 wide.
pub(super) fn composite_sheet(content: &[u8]) -> Sheet {
    let mut sheet = Sheet::new(content);
    let map = b"/CIDInit /ProcSet findresource begin begincmap \
        1 begincodespacerange <0000> <FFFF> endcodespacerange \
        3 beginbfchar <0001> <0041> <0002> <0042> <0003> <0020> endbfchar endcmap";
    let map = sheet
        .document
        .add_object(Stream::new(dictionary! {}, map.to_vec()));
    let descendant = sheet.document.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Kai",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"), "Supplement" => 0,
        },
        "DW" => 500,
        "W" => vec![1.into(), vec![700.into(), 300.into(), 250.into()].into()],
    });
    let font = dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Kai",
        "Encoding" => "Identity-H", "ToUnicode" => map,
        "DescendantFonts" => vec![descendant.into()],
    };
    let resources = dictionary! { "Font" => dictionary! { "F0" => font } };
    let page = sheet.document.get_dictionary_mut(sheet.page).unwrap();
    page.set("Resources", resources);
    sheet
}

fn wider(bbox: Rect, by: f64) -> Rect {
    Rect {
        width: bbox.width + by,
        ..bbox
    }
}

/// Every way of showing text, each with something after it that is placed by
/// it: the letters move apart, from where the run starts, by what was asked
/// as the reader sees it, and nothing else moves.
#[test]
fn the_letters_go_apart_and_what_follows_stays() {
    let ways: [&[u8]; 9] = [
        b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 100 700 Td [(Hel) -30 (lo)] TJ ( world) Tj 0 -20 Td (below) Tj ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td (Hello) ' ( world) Tj (below) ' ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td 2 1 (Hello) \" ( world) Tj (below) ' ET",
        b"q BT /F1 12 Tf 100 700 Td (Hello) Tj T* ( world) Tj ET Q BT /F1 9 Tf 9 9 Td (x) Tj ET",
        b"BT /F1 1 Tf 12 0 0 12 100 700 Tm (Hello) Tj ( world) Tj ET",
        b"2 0 0 2 0 0 cm BT /F1 6 Tf 50 350 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 80 Tz 1 Tc 3 Tw 100 700 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 14 TL 50 Tz -1 0 0 1 300 700 Tm (Hello) Tj ( world) Tj T* (x) Tj ET",
    ];
    for way in ways {
        let shown = String::from_utf8_lossy(way);
        let mut sheet = Sheet::new(way);
        let before = sheet.runs();
        let had = sheet.letter_spacing("Hello");
        for points in [1.5, -0.75, 0.0, had] {
            sheet.change_run("Hello", spaced(points));
            let after = sheet.runs();
            assert_eq!(after.len(), before.len());
            let start = |bbox: Rect| {
                let mirrored = shown.contains("-1 0 0 1");
                bbox.x + if mirrored { bbox.width } else { 0.0 }
            };
            let wanted = wider(before[0].bbox, 5.0 * (points - had));
            assert!(near(after[0].bbox.width, wanted.width), "{points} {shown}");
            assert!(near(start(after[0].bbox), start(before[0].bbox)), "{shown}");
            assert!(near(baseline(&after[0]), baseline(&before[0])), "{shown}");
            for (after, before) in after.iter().zip(&before).skip(1) {
                assert!(same(after.bbox, before.bbox), "{points} {shown}");
            }
            assert!(near(sheet.letter_spacing("Hello"), points), "{shown}");
        }
    }
}

/// `Tc` goes after a code and not after a byte: two bytes are one letter.
#[test]
fn a_letter_of_two_bytes_is_spaced_once() {
    let mut sheet = composite_sheet(b"BT /F0 10 Tf 100 700 Td <000100020001> Tj <0002> Tj ET");
    let before = sheet.runs();
    sheet.change_run("ABA", spaced(2.0));
    let after = sheet.runs();
    assert!(same(after[0].bbox, wider(before[0].bbox, 6.0)));
    assert!(same(after[1].bbox, before[1].bbox));
}

/// The runs of a line follow one another, and it keeps its edge: that of its
/// letters, which what is added after the last one is no part of.
#[test]
fn a_line_of_several_runs_keeps_its_edge() {
    let content = b"BT /F1 10 Tf 100 700 Td (one ) Tj 1 0 0 rg (two ) Tj 0 g (six) Tj \
        0 -30 Td (after) Tj ET";
    for (anchor, part) in [
        (LineAnchor::Left, 0.0),
        (LineAnchor::Center, 0.5),
        (LineAnchor::Right, 1.0),
    ] {
        let mut sheet = Sheet::new(content);
        let before = sheet.runs();
        let text = StyledText {
            lines: vec![before[..3].to_vec()],
            anchor,
        };
        sheet.change(&[text], spaced(1.0)).unwrap();
        let after = sheet.runs();
        let end = |run: &TextRun| run.bbox.x + run.bbox.width;
        // Eleven letters, ten of them with another after it.
        assert!(near(after[0].bbox.x, before[0].bbox.x - part * 10.0));
        assert!(near(after[1].bbox.x, end(&after[0])));
        assert!(near(after[2].bbox.x, end(&after[1])));
        assert!(near(end(&after[2]), end(&before[2]) + 11.0 - part * 10.0));
        assert!(same(after[3].bbox, before[3].bbox));
    }
}

#[test]
fn the_line_under_the_text_is_as_long_as_it() {
    let mut sheet = Sheet::new(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET");
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    sheet.restyle("Hello", underline);
    let plain = sheet.run("Hello").bbox.width;
    for points in [2.0, -1.0] {
        sheet.change_run("Hello", spaced(points));
        let located = sheet.located();
        assert_eq!(located.paths.len(), 1);
        let line = located.paths[0].item.bbox;
        let run = sheet.run("Hello").bbox;
        assert!(near(line.x, run.x) && near(line.width, run.width));
        assert!(near(run.width, plain + 5.0 * points));
        assert_eq!(sheet.look("Hello"), underline);
    }
}

/// The size leaves the spacing as it is and the other way round, whichever is
/// given first, and in one edit.
#[test]
fn a_size_and_a_letter_spacing_go_together() {
    let content = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET";
    let both = TextChange {
        size: Some(24.0),
        ..spaced(2.0)
    };
    for steps in [
        vec![spaced(2.0), sized(24.0)],
        vec![sized(24.0), spaced(2.0)],
        vec![both],
        vec![both, spaced(-1.0), sized(6.0), both],
    ] {
        let mut sheet = Sheet::new(content);
        let before = sheet.runs();
        for step in steps {
            sheet.change_run("Hello", step);
        }
        let after = sheet.runs();
        assert!(near(after[0].bbox.width, 2.0 * before[0].bbox.width + 10.0));
        assert!(near(after[0].bbox.height, 24.0));
        assert!(near(sheet.letter_spacing("Hello"), 2.0));
        assert!(same(after[1].bbox, before[1].bbox));
    }
}

#[test]
fn a_letter_spacing_that_cannot_be_read_changes_nothing() {
    let mut sheet = Sheet::new(b"BT /F1 10 Tf 100 700 Td (Hello) Tj ( world) Tj ET");
    let before = sheet.bytes();
    let run = |sheet: &Sheet| StyledText::single(sheet.run("Hello"));
    for points in [-2.01, 10.01, f64::NAN, f64::INFINITY] {
        let text = run(&sheet);
        let said = sheet.change(&[text], spaced(points));
        assert!(
            matches!(
                said,
                Err(EditError::TextStyleRefused(
                    TextStyleRefusal::LetterSpacingOutOfRange
                ))
            ),
            "{points}: {said:?}"
        );
        assert_eq!(sheet.bytes(), before, "{points}");
    }
    // It goes by the size the text is given with it.
    let text = run(&sheet);
    let bigger = TextChange {
        size: Some(20.0),
        ..spaced(15.0)
    };
    sheet.change(&[text], bigger).expect("not even an em");
    for points in [-4.0, 20.0] {
        sheet.change_run("Hello", spaced(points));
    }
}

/// What takes no size takes no spacing: text of a scan, what cuts out, a font
/// that draws its own letters.
#[test]
fn text_that_takes_no_size_takes_no_letter_spacing() {
    for (state, why) in [
        ("3 Tr", TextStyleRefusal::Invisible),
        ("7 Tr", TextStyleRefusal::Clips),
        ("0 Tz", TextStyleRefusal::NoSize),
        ("1 0 0 0 0 0 cm", TextStyleRefusal::NoSize),
    ] {
        let content = format!("{state} BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let mut sheet = Sheet::with(content.as_bytes(), helvetica_resources());
        let before = sheet.bytes();
        let text = StyledText::single(sheet.run("Hello"));
        let said = sheet.change(&[text], spaced(1.0));
        assert!(
            matches!(said, Err(EditError::TextStyleRefused(refusal)) if refusal == why),
            "{state}: {said:?}"
        );
        assert_eq!(sheet.bytes(), before);
    }
}
