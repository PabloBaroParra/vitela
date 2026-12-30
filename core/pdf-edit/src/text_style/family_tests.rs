//! Another font family for text that is there.

use super::spacing_tests::composite_sheet;
use super::tests::{baseline, near, same, Sheet};
use super::*;
use crate::fixture::{document_with_content, helvetica_resources};
use lopdf::{dictionary, Object, Stream};
use pdf_document::TextRunLook;

const HELLO: &[u8] = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET";

fn family(family: FontFamily) -> TextChange {
    TextChange {
        family: Some(family),
        ..TextChange::default()
    }
}

fn try_give(sheet: &mut Sheet, texts: &[&str], asked: TextChange) -> Result<(), EditError> {
    let runs: Vec<TextRun> = texts.iter().map(|text| sheet.run(text)).collect();
    let texts = styled_texts(&sheet.runs(), &runs);
    set_text_style(&mut sheet.document, sheet.page, &texts, asked)
}

fn give(sheet: &mut Sheet, texts: &[&str], asked: TextChange) {
    try_give(sheet, texts, asked).expect("the text takes it");
}

fn base_font(sheet: &Sheet, text: &str) -> String {
    let runs = [sheet.run(text)];
    let offer = text_style_offer(&sheet.document, sheet.page, &runs).unwrap();
    offer[0].style.base_font.clone()
}

/// As wide as `text` is in `font` at `size`, by the letters alone.
fn width_in(font: &str, text: &str, size: f64) -> f64 {
    let info = crate::encoding::fallback::standard_font_info(font, "F");
    info.width_of(&info.encode(text).unwrap()) * size
}

fn simple(base: &str) -> Dictionary {
    dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => base,
        "Encoding" => "WinAnsiEncoding",
    }
}

fn sheet_with(content: &[u8], fonts: Dictionary) -> Sheet {
    Sheet::with(content, dictionary! { "Font" => fonts })
}

#[test]
fn every_family_keeps_the_weight_the_slant_and_what_follows() {
    let faces = [
        ("ABCDEF+Lato-Regular", "Helvetica", "Times-Roman", "Courier"),
        (
            "Arial-BoldMT",
            "Helvetica-Bold",
            "Times-Bold",
            "Courier-Bold",
        ),
        (
            "Georgia-Italic",
            "Helvetica-Oblique",
            "Times-Italic",
            "Courier-Oblique",
        ),
        (
            "Times-BoldItalic",
            "Helvetica-BoldOblique",
            "Times-BoldItalic",
            "Courier-BoldOblique",
        ),
    ];
    let ways: [&[u8]; 5] = [
        HELLO,
        b"BT /F1 12 Tf 100 700 Td [(Hel) (lo)] TJ ( world) Tj ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td (Hello) ' ( world) Tj ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td 2 0 (Hello) \" ( world) Tj ET",
        b"BT /F1 1 Tf 12 0 0 12 100 700 Tm (Hello) Tj ( world) Tj ET",
    ];
    for (own, helvetica, times, courier) in faces {
        for (asked, face) in FontFamily::ALL.into_iter().zip([helvetica, times, courier]) {
            for way in ways {
                let mut sheet = sheet_with(way, dictionary! { "F1" => simple(own) });
                let (before, next) = (sheet.run("Hello"), sheet.run(" world"));
                give(&mut sheet, &["Hello"], family(asked));
                let after = sheet.run("Hello");
                assert_eq!(base_font(&sheet, "Hello"), face);
                assert_eq!(base_font(&sheet, " world"), own);
                assert!(near(after.bbox.x, 100.0) && near(baseline(&after), baseline(&before)));
                assert!(near(after.bbox.width, width_in(face, "Hello", 12.0)));
                assert!(same(sheet.run(" world").bbox, next.bbox));
            }
        }
    }
}

/// `Tw` never reached the space of a font of two bytes, and does reach the
/// one that takes its place.
#[test]
fn a_composite_run_is_written_in_one_byte_and_no_wider_for_it() {
    let mut sheet =
        composite_sheet(b"BT /F0 12 Tf 5 Tw 100 700 Td <000100030002> Tj <00030001> Tj ET");
    let next = sheet.run(" A");
    give(&mut sheet, &["A B"], family(FontFamily::Helvetica));
    let after = sheet.run("A B");
    assert_eq!(base_font(&sheet, "A B"), "Helvetica");
    assert!(near(after.bbox.width, width_in("Helvetica", "A B", 12.0)));
    assert!(same(sheet.run(" A").bbox, next.bbox));
    let state = PaintState::read(&sheet.located_run(" A").paint_state);
    assert_eq!(state.word_spacing, 5.0);
}

/// A subset numbers its letters as it likes: code 32 is no space here, though
/// `Tw` widens it, and the space is another.
#[test]
fn a_subset_is_written_by_what_its_codes_say() {
    let subset = dictionary! {
        "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Lato-Regular",
        "FirstChar" => 32, "LastChar" => 34,
        "Widths" => vec![600.into(), 300.into(), 250.into()],
        "Encoding" => dictionary! {
            "Differences" => vec![32.into(), "H".into(), "eacute".into(), "space".into()],
        },
    };
    let content = b"BT /F1 10 Tf 4 Tw 100 700 Td ( !\"!) Tj (!) Tj ET";
    let mut sheet = sheet_with(content, dictionary! { "F1" => subset.clone() });
    let next = sheet.run("é");
    give(&mut sheet, &["Hé é"], family(FontFamily::TimesRoman));
    let after = sheet.run("Hé é");
    let letters = width_in("Times-Roman", "Hé é", 10.0);
    assert!(near(after.bbox.width, letters + 4.0), "{:?}", after.bbox);
    assert!(same(sheet.run("é").bbox, next.bbox));
    // `Tw`, a number by now, does not grow with the size.
    let mut larger = sheet_with(content, dictionary! { "F1" => subset });
    let mut asked = family(FontFamily::TimesRoman);
    asked.size = Some(20.0);
    give(&mut larger, &["Hé é"], asked);
    assert!(near(larger.run("Hé é").bbox.width, 2.0 * letters + 4.0));
}

#[test]
fn letters_that_are_not_known_or_not_there_refuse_it_all() {
    let embedded = |mut font: Dictionary| {
        let program = Object::Reference((900, 0));
        font.set("FontDescriptor", dictionary! { "FontFile2" => program });
        font
    };
    let mut no_encoding = simple("ABCDEF+Lato-Regular");
    no_encoding.remove(b"Encoding");
    let mut odd = simple("Lato-Regular");
    odd.set(
        "Encoding",
        dictionary! { "Differences" => vec![65.into(), "Omega".into()] },
    );
    let mut unknown = simple("Lato-Regular");
    unknown.set(
        "Encoding",
        dictionary! { "Differences" => vec![65.into(), "g123".into()] },
    );
    let mut symbol = simple("Symbol");
    symbol.remove(b"Encoding");
    for font in [embedded(no_encoding), odd, unknown, symbol] {
        let fonts = dictionary! { "F1" => simple("Helvetica"), "F2" => font };
        let content = b"BT /F1 12 Tf 100 700 Td (good) Tj /F2 12 Tf (BA) Tj ET";
        let mut sheet = sheet_with(content, fonts);
        refuses(&mut sheet);
    }
    // Its two tables say two things of the same code.
    let map = b"begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
        1 beginbfchar <41> <0042> endbfchar endcmap";
    let (mut document, page) = document_with_content(
        b"BT /F1 12 Tf 100 700 Td (good) Tj /F2 12 Tf (BA) Tj ET",
        helvetica_resources(),
    );
    let map = document.add_object(Stream::new(dictionary! {}, map.to_vec()));
    let mut two = simple("Lato-Regular");
    two.set("ToUnicode", map);
    let fonts = dictionary! { "F1" => simple("Helvetica"), "F2" => two };
    let resources = dictionary! { "Font" => fonts };
    (document.get_dictionary_mut(page).unwrap()).set("Resources", resources);
    refuses(&mut Sheet { document, page });
    // Without a map nothing says what the codes of a composite font are.
    let mut sheet = composite_sheet(b"BT /F0 12 Tf 100 700 Td <0001> Tj <00010009> Tj ET");
    refuses(&mut sheet);
}

/// Every text of the page is asked for, and nothing at all is changed.
fn refuses(sheet: &mut Sheet) {
    let before = sheet.document.clone();
    let texts: Vec<_> = sheet.runs().into_iter().map(StyledText::single).collect();
    let asked = family(FontFamily::Courier);
    let refused = set_text_style(&mut sheet.document, sheet.page, &texts, asked);
    let why = TextStyleRefusal::LettersMissing;
    assert_eq!(refused, Err(EditError::TextStyleRefused(why)));
    assert_eq!(sheet.document.objects, before.objects);
}

#[test]
fn the_lines_of_a_run_are_as_long_as_it() {
    let lined = TextRunLook {
        underline: true,
        strike: true,
        ..TextRunLook::default()
    };
    let mut sheet = Sheet::new(HELLO);
    sheet.restyle("Hello", lined);
    give(&mut sheet, &["Hello"], family(FontFamily::Courier));
    let run = sheet.run("Hello").bbox;
    assert!(near(run.width, 36.0));
    let paths = sheet.located().paths;
    assert_eq!(paths.len(), 2);
    for path in &paths {
        assert!(near(path.item.bbox.x, run.x) && near(path.item.bbox.width, run.width));
    }
    assert_eq!(sheet.look("Hello"), lined);
}

/// What made it bold or slanted without a face for it still does.
#[test]
fn a_faked_bold_and_slant_stay_faked() {
    let faked = TextRunLook {
        bold: true,
        italic: true,
        ..TextRunLook::default()
    };
    let mut sheet = Sheet::new(HELLO);
    sheet.restyle("Hello", faked);
    give(&mut sheet, &["Hello"], family(FontFamily::TimesRoman));
    assert_eq!(base_font(&sheet, "Hello"), "Times-Roman");
    assert_eq!(sheet.look("Hello"), faked);
    assert_eq!(sheet.look(" world"), TextRunLook::default());
}

/// Neither is on the page before, so both would be given the first free name;
/// and a font that is there is not added again.
#[test]
fn two_weights_in_one_edit_are_two_fonts() {
    let fonts = dictionary! { "F1" => simple("Helvetica"), "F2" => simple("Helvetica-Bold") };
    let content = b"BT /F1 12 Tf 100 700 Td (one ) Tj /F2 12 Tf (two ) Tj /F1 12 Tf (three) Tj ET";
    let mut sheet = sheet_with(content, fonts);
    let texts = ["one ", "two ", "three"];
    let line = StyledText {
        lines: vec![sheet.runs()],
        anchor: pdf_document::LineAnchor::Left,
    };
    let asked = family(FontFamily::Courier);
    set_text_style(&mut sheet.document, sheet.page, &[line], asked).unwrap();
    assert_eq!(base_font(&sheet, "one "), "Courier");
    assert_eq!(base_font(&sheet, "two "), "Courier-Bold");
    let (one, two, three) = (
        sheet.run(texts[0]),
        sheet.run(texts[1]),
        sheet.run(texts[2]),
    );
    assert_eq!(one.resource_font_name, three.resource_font_name);
    // One after the other, as they were.
    assert!(near(two.bbox.x, 100.0 + 4.0 * 7.2) && near(three.bbox.x, 100.0 + 8.0 * 7.2));
    give(&mut sheet, &texts, family(FontFamily::Helvetica));
    assert_eq!(sheet.run("one ").resource_font_name, "F1");
    assert_eq!(sheet.run("two ").resource_font_name, "F2");
}

/// A file can embed part of a font under the plain name of a standard one.
#[test]
fn an_embedded_font_by_a_standard_name_is_not_written_in() {
    let mut partial = simple("Times-Roman");
    let program = Object::Reference((900, 0));
    partial.set("FontDescriptor", dictionary! { "FontFile" => program });
    let fonts = dictionary! { "F1" => simple("Helvetica"), "F2" => partial };
    let mut sheet = sheet_with(HELLO, fonts);
    give(&mut sheet, &["Hello"], family(FontFamily::TimesRoman));
    assert_ne!(sheet.run("Hello").resource_font_name, "F2");
}

#[test]
fn a_family_and_a_size_go_together_and_one_after_the_other() {
    let both = TextChange {
        size: Some(20.0),
        letter_spacing: Some(1.0),
        fill: Some([1.0, 0.0, 0.0]),
        ..family(FontFamily::TimesRoman)
    };
    let mut at_once = Sheet::new(HELLO);
    give(&mut at_once, &["Hello", " world"], both);
    let mut in_turn = Sheet::new(HELLO);
    for asked in [
        family(FontFamily::Courier),
        TextChange {
            family: None,
            ..both
        },
        family(FontFamily::TimesRoman),
    ] {
        give(&mut in_turn, &["Hello", " world"], asked);
    }
    for text in ["Hello", " world"] {
        assert_eq!(base_font(&at_once, text), "Times-Roman");
        assert_eq!(base_font(&in_turn, text), "Times-Roman");
        assert!(same(at_once.run(text).bbox, in_turn.run(text).bbox));
        assert_eq!(at_once.fill_of(text), Some([1.0, 0.0, 0.0]));
    }
    let wide = width_in("Times-Roman", "Hello", 20.0) + 5.0;
    assert!(near(at_once.run("Hello").bbox.width, wide));
}

#[test]
fn the_family_it_has_is_no_change() {
    let fonts = dictionary! { "F1" => simple("ABCDEF+Helvetica-Bold") };
    for mut sheet in [Sheet::new(HELLO), sheet_with(HELLO, fonts)] {
        let before = sheet.content();
        give(&mut sheet, &["Hello"], family(FontFamily::Helvetica));
        assert_eq!(sheet.content(), before);
        assert_eq!(sheet.run("Hello").resource_font_name, "F1");
    }
}

/// The font goes where the names of the form are looked up.
#[test]
fn text_in_a_form_has_its_font_there() {
    let form = Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 700.into()],
            "Resources" => helvetica_resources(),
        },
        b"BT /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET".to_vec(),
    );
    let mut resources = helvetica_resources();
    resources.set("XObject", dictionary! { "Fx" => form });
    let mut sheet = Sheet::with(b"/Fx Do", resources);
    let next = sheet.run(" it");
    give(&mut sheet, &["in"], family(FontFamily::Courier));
    assert_eq!(base_font(&sheet, "in"), "Courier");
    assert_eq!(base_font(&sheet, " it"), "Helvetica");
    assert!(same(sheet.run(" it").bbox, next.bbox));
}

/// What a code of a font in the file is, the file has to say in one way only.
#[test]
fn a_code_is_a_letter_only_where_the_file_says_so() {
    let named = |name: &str| {
        let differences = vec![65.into(), Object::from(name)];
        Object::from(dictionary! { "Differences" => differences })
    };
    for (name, encoding, text, map, taken) in [
        ("Wingdings", "WinAnsiEncoding".into(), "A", "0041", false),
        ("Lato", named("A"), "A", "", true),
        ("Lato", named("A"), "AB", "", false),
        ("Lato", "Unknown".into(), "A", "", false),
        ("Lato", "WinAnsiEncoding".into(), "A", "0042", false),
        ("Lato", named("B"), "A", "0041", false),
        ("Lato", named("g123"), "A", "0041", true),
    ] {
        let cmap = format!("begincmap 1 beginbfchar <41> <{map}> endbfchar endcmap");
        let mut sheet = Sheet::new(format!("BT /F1 12 Tf ({text}) Tj ET").as_bytes());
        let cmap = Stream::new(dictionary! {}, cmap.into());
        let cmap = sheet.document.add_object(cmap);
        let font = dictionary! {
            "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => format!("ABCDEF+{name}"),
            "Encoding" => encoding, "ToUnicode" => cmap,
            "FontDescriptor" => dictionary! { "FontFile2" => cmap },
        };
        let page = sheet.document.get_dictionary_mut(sheet.page).unwrap();
        let fonts = dictionary! { "F1" => font };
        page.set("Resources", dictionary! { "Font" => fonts });
        let texts = [StyledText::single(sheet.runs().remove(0))];
        let asked = family(FontFamily::Courier);
        let given = set_text_style(&mut sheet.document, sheet.page, &texts, asked);
        assert_eq!(given.is_ok(), taken, "{name} {text} {map}");
    }
}

#[test]
fn pictures_and_columns_in_a_composite_font_are_refused() {
    for (key, value) in [("BaseFont", "Wingdings"), ("Encoding", "Identity-V")] {
        let mut sheet = composite_sheet(b"BT /F0 12 Tf 100 700 Td <0001> Tj ET");
        let page = sheet.document.get_dictionary_mut(sheet.page).unwrap();
        let mut font = page.get_mut(b"Resources").unwrap();
        for name in [&b"Font"[..], b"F0"] {
            font = font.as_dict_mut().unwrap().get_mut(name).unwrap();
        }
        font.as_dict_mut().unwrap().set(key, value);
        refuses(&mut sheet);
    }
}
