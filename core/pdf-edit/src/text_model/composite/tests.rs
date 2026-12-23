use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use pdf_document::{FontKind, PageId, Rotation};

use crate::fixture::{document_with_content, helvetica_resources};
use crate::text_model::{text_model, TextModel};

/// `F0`, called `name` and described by `descriptor`, next to Helvetica.
fn fonts(name: &str, descriptor: Dictionary) -> Dictionary {
    let mut resources = helvetica_resources();
    let fonts = resources.get_mut(b"Font").unwrap().as_dict_mut().unwrap();
    fonts.set(
        "F0",
        dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => name, "Encoding" => "Identity-H",
            "DescendantFonts" => vec![dictionary! {
                "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => name, "DW" => 500,
                "FontDescriptor" => descriptor,
            }.into()],
        },
    );
    resources
}

fn model_in(document: &Document, page: ObjectId) -> Option<TextModel> {
    let at = (100.0, 295.0);
    text_model(document, page, PageId(0), Rotation::None, at, |_| true).expect("a readable page")
}

fn model(content: &str, resources: Dictionary) -> TextModel {
    let (document, page) = document_with_content(content.as_bytes(), resources);
    model_in(&document, page).expect("a text to look like")
}

/// The standard font for text in a font called `name`.
fn face(name: &str, descriptor: Dictionary) -> String {
    let found = model(
        "BT /F0 12 Tf 100 300 Td <00010002> Tj ET",
        fonts(name, descriptor),
    );
    assert_eq!(
        found.paint.standard_font.as_ref(),
        Some(&found.style.base_font)
    );
    let name = &found.style.base_font;
    assert_eq!(found.style.bold, name.contains("Bold"), "{name}");
    let is_slanted = name.contains("Italic") || name.contains("Oblique");
    assert_eq!(found.style.italic, is_slanted, "{name}");
    name.clone()
}

/// As Chrome, LibreOffice, Word and Google Docs call them.
#[test]
fn the_face_is_the_one_the_font_is_called_by() {
    for (name, expected) in [
        ("AAAAAA+ArialMT", "Helvetica"),
        ("AAAAAA+Arial-BoldMT", "Helvetica-Bold"),
        ("Calibri,Bold", "Helvetica-Bold"),
        ("BCDEEE+Calibri-BoldItalic", "Helvetica-BoldOblique"),
        ("BAAAAA+LiberationSerif-Italic", "Times-Italic"),
        ("CAAAAA+LiberationSans", "Helvetica"),
        ("TimesNewRomanPSMT", "Times-Roman"),
        ("BAAAAA+TimesNewRomanPS-BoldMT", "Times-Bold"),
        ("DAAAAA+Consolas", "Courier"),
        ("EAAAAA+CourierNewPS-BoldItalicMT", "Courier-BoldOblique"),
        ("Times-Roman-Identity-H", "Times-Roman"),
    ] {
        assert_eq!(face(name, dictionary! { "Flags" => 4 }), expected, "{name}");
    }
}

/// A style is a word of the name, and not some letters of another.
#[test]
fn a_style_is_a_word_of_the_name() {
    for (name, expected) in [
        ("ABCDEF+MonotypeCorsiva", "Helvetica"),
        ("MonoTypeCorsiva", "Helvetica"),
        ("MONOTYPECORSIVA", "Helvetica"),
        ("monotypecorsiva", "Helvetica"),
        ("ABCDEF+BlackadderITC-Regular", "Helvetica"),
        ("BLACKADDERITC-REGULAR", "Helvetica"),
        ("ABCDEF+Boldini", "Helvetica"),
        ("Boldini-Bold", "Helvetica-Bold"),
        ("Kimono-Regular", "Helvetica"),
        ("NotoSansCJKjp-DemiLight", "Helvetica"),
        ("Arial-BoldMT", "Helvetica-Bold"),
        ("Arial Bold", "Helvetica-Bold"),
        ("Calibri,BoldItalic", "Helvetica-BoldOblique"),
        ("ArialBlack", "Helvetica-Bold"),
        ("SegoeUI-Semibold", "Helvetica-Bold"),
        ("SegoeUI-SemiboldItalic", "Helvetica-BoldOblique"),
        ("OpenSans-SemiBold", "Helvetica-Bold"),
        ("TeXGyreHeros-DemiBold", "Helvetica-Bold"),
        ("FranklinGothic-Demi", "Helvetica-Bold"),
        ("Inter-ExtraBold", "Helvetica-Bold"),
        ("Inter-Extrabold", "Helvetica-Bold"),
        ("Avenir-Heavy", "Helvetica-Bold"),
        ("Futura-Bold2", "Helvetica-Bold"),
        ("RobotoMono-Regular", "Courier"),
        ("IBMPlexMono", "Courier"),
        ("SFMono-Bold", "Courier-Bold"),
        ("DejaVuSansMono-Oblique", "Courier-Oblique"),
        ("Monospace821BT-Roman", "Courier"),
        ("CourierNew", "Courier"),
        ("Consolas", "Courier"),
        ("LucidaConsole", "Courier"),
        ("arial,bold", "Helvetica-Bold"),
        ("arialbold", "Helvetica-Bold"),
        ("timesnewromanpsbolditalicmt", "Times-BoldItalic"),
        ("robotomono", "Courier"),
        ("couriernew", "Courier"),
        ("consolas", "Courier"),
        ("ARIALBOLDMT", "Helvetica-Bold"),
        ("COURIERNEW,BOLD", "Courier-Bold"),
        ("GEORGIA-ITALIC", "Times-Italic"),
        ("DEJAVUSANSMONO", "Courier"),
    ] {
        assert_eq!(face(name, dictionary! { "Flags" => 4 }), expected, "{name}");
    }
}

#[test]
fn a_name_that_says_nothing_leaves_it_to_the_descriptor() {
    let name = "CIDFont+F1";
    for (descriptor, expected) in [
        (dictionary! {}, "Helvetica"),
        (dictionary! { "Flags" => 4 | 2 }, "Times-Roman"),
        (dictionary! { "Flags" => 4 | 1 }, "Courier"),
        (dictionary! { "Flags" => 4 | 1 << 18 }, "Helvetica-Bold"),
        (dictionary! { "Flags" => 4 | 2 | 1 << 6 }, "Times-Italic"),
        (dictionary! { "FontWeight" => 700 }, "Helvetica-Bold"),
        (dictionary! { "ItalicAngle" => -12 }, "Helvetica-Oblique"),
        // Chrome says as much of the regular Georgia.
        (dictionary! { "Flags" => 6, "StemV" => 130 }, "Times-Roman"),
    ] {
        assert_eq!(face(name, descriptor.clone()), expected, "{descriptor:?}");
    }
}

/// How it is written, too: the letters are `VText.` ones from the first.
#[test]
fn new_text_is_never_in_the_composite_font() {
    let resources = fonts("AAAAAA+Georgia-Bold", dictionary! {});
    let content = b"BT 1 0 0 rg /F0 12 Tf 100 300 Td <00010002> Tj ET";
    let (document, page) = document_with_content(content, resources);
    let found = model_in(&document, page).expect("a text to look like");
    let (run, paint) = found.at(&document, page, (100.0, 280.0), "new").unwrap();
    assert_eq!(run.resource_font_name, "VText.Times-Bold");
    assert_eq!(run.font_kind, FontKind::Standard14);
    assert_eq!(paint.standard_font.as_deref(), Some("Times-Bold"));
    // n, e and w of Times-Bold.
    assert!((run.bbox.width - 12.0 * (0.556 + 0.444 + 0.722)).abs() < 1e-9);
    assert_eq!(found.style.fill_rgb, [1.0, 0.0, 0.0]);
    assert_eq!(
        found.with_its_font((run.clone(), paint.clone())),
        (run, paint)
    );
}

/// What is painted twice as thick or leaning is one bold and one slant.
#[test]
fn a_faked_style_is_that_of_the_face() {
    for name in ["AAAAAA+ArialMT", "AAAAAA+Arial-BoldItalicMT"] {
        for page in ["", "1 0 0 -1 0 600 cm 1 0 0 -1 0 600 cm "] {
            let content = format!(
                "{page}BT 1 0 0 rg 1 0 0 RG 2 Tr /F0 1 Tf 12 0 2.55 12 100 300 Tm <00010002> Tj ET"
            );
            let resources = fonts(name, dictionary! {});
            let (document, object) = document_with_content(content.as_bytes(), resources);
            let found = model_in(&document, object).expect("a text to look like");
            assert_eq!(found.style.base_font, "Helvetica-BoldOblique");
            assert_eq!(found.style.render_mode, 0);
            assert!((found.style.font_size - 12.0).abs() < 1e-9);
            let (run, paint) = found.at(&document, object, (100.0, 280.0), "i").unwrap();
            assert!(paint.state.ends_with(b" 0 Tr"), "filled only");
            // Upright, or the box would be wider than the letter.
            assert!((run.bbox.width - 12.0 * 0.278).abs() < 1e-9, "{run:?}");
        }
    }
}

/// All the ways a page can lean its text: in either matrix, in both, and with
/// each of them turned.
#[test]
fn a_slant_is_taken_out_of_wherever_it_is() {
    for (page, text) in [
        ("1 0 .25 1 0 0 cm", "1 0 0 1 25 300"),
        ("1 0 .1 1 0 0 cm", "1 0 .15 1 70 300"),
        ("-0.25 -1 1 0 0 0 cm", "0 1 -1 0 -300 25"),
        ("2 0 0 -.5 0 600 cm", "0.5 0 -.125 -2 50 600"),
    ] {
        let content = format!("q {page} BT /F0 12 Tf {text} Tm <00010002> Tj ET Q");
        let resources = fonts("AAAAAA+ArialMT", dictionary! {});
        let (mut document, object) = document_with_content(content.as_bytes(), resources);
        let found = model_in(&document, object).expect(page);
        assert_eq!(found.style.base_font, "Helvetica-Oblique", "{page}");
        let (run, paint) = found.at(&document, object, (100.0, 200.0), "i").unwrap();
        assert!(
            (run.bbox.width - 12.0 * 0.222).abs() < 1e-6,
            "{page} {run:?}"
        );
        crate::insert_painted_text(&mut document, object, &run, &paint).unwrap();
        let located = crate::parse::read_located_content(&document, object).unwrap();
        let saved = located.text_runs.last().unwrap();
        let placed = saved.placement.text_matrix.then(saved.placement.ctm);
        for (is, wanted) in [
            (placed.a, 1.0),
            (placed.b, 0.0),
            (placed.c, 0.0),
            (placed.d, 1.0),
        ] {
            assert!((is - wanted).abs() < 1e-6, "{page} {placed:?}");
        }
        for (shown, saved) in [
            (run.bbox.x, saved.run.bbox.x),
            (run.bbox.y, saved.run.bbox.y),
            (run.bbox.width, saved.run.bbox.width),
            (run.bbox.height, saved.run.bbox.height),
        ] {
            assert!((shown - saved).abs() < 1e-6, "{page}");
        }
    }
}

/// With nothing in its letters, the outline is all there is to see.
#[test]
fn the_outline_of_letters_not_filled_stays() {
    for (state, mode, face) in [
        (dictionary! { "ca" => 0, "CA" => 1 }, 2, "Helvetica"),
        (
            dictionary! { "ca" => Object::Real(0.5) },
            0,
            "Helvetica-Bold",
        ),
    ] {
        let mut resources = fonts("AAAAAA+ArialMT", dictionary! {});
        resources.set("ExtGState", dictionary! { "G" => state });
        let found = model(
            "BT /G gs 2 Tr /F0 12 Tf 100 300 Td <00010002> Tj ET",
            resources,
        );
        assert_eq!(found.style.render_mode, mode);
        assert_eq!(found.style.base_font, face);
    }
}

/// Letters with an outline of their own are not a bold.
#[test]
fn an_outline_in_another_colour_stays() {
    let content = "BT 1 g 0 0 1 RG 2 Tr /F0 12 Tf 100 300 Td <00010002> Tj ET";
    let found = model(content, fonts("AAAAAA+ArialMT", dictionary! {}));
    assert_eq!(found.style.base_font, "Helvetica");
    assert_eq!(found.style.render_mode, 2);
    assert!(!found.paint.state.ends_with(b" 0 Tr"));
}

/// `Tc` comes once after each code of two bytes, as it does after each letter
/// of the new text. After one put on its own it says nothing.
#[test]
fn letters_are_as_far_apart_as_they_look() {
    for (shown, apart) in [
        ("<00010002> Tj", 3.0),
        ("[<0001> -20 <0002>] TJ", 3.0),
        ("<0001> Tj 9 0 Td <0002> Tj", 0.0),
    ] {
        let content = format!("BT 1.5 Tc /F0 6 Tf 2 0 0 2 100 300 Tm {shown} ET");
        let resources = fonts("AAAAAA+ArialMT", dictionary! {});
        let (document, page) = document_with_content(content.as_bytes(), resources);
        let found = model_in(&document, page).expect("a text to look like");
        assert!((found.style.char_spacing - apart).abs() < 1e-9, "{shown}");
        assert!((found.style.font_size - 12.0).abs() < 1e-9);
        let (run, _) = found.at(&document, page, (100.0, 280.0), "ii").unwrap();
        let width = 2.0 * (12.0 * 0.222 + apart);
        assert!((run.bbox.width - width).abs() < 1e-9, "{shown} {run:?}");
    }
}

/// A page with a text in `F0` and another further away.
fn two_texts(resources: Dictionary) -> (Document, ObjectId) {
    let content =
        b"q BT /F0 12 Tf 100 300 Td <00010002> Tj ET Q BT /F1 9 Tf 100 312 Td (next) Tj ET";
    document_with_content(content, resources)
}

fn font_of(document: &mut Document, page: ObjectId) -> &mut Dictionary {
    let page = document.get_dictionary_mut(page).unwrap();
    let resources = page.get_mut(b"Resources").unwrap().as_dict_mut().unwrap();
    let fonts = resources.get_mut(b"Font").unwrap().as_dict_mut().unwrap();
    fonts.get_mut(b"F0").unwrap().as_dict_mut().unwrap()
}

fn change_font(document: &mut Document, page: ObjectId, key: &str, value: impl Into<Object>) {
    font_of(document, page).set(key, value);
}

fn is_a_model(document: &Document, page: ObjectId) -> bool {
    model_in(document, page).expect("the next is near").run.text != "next"
}

#[test]
fn a_font_whose_part_has_no_name_goes_by_its_own() {
    let (mut document, page) = two_texts(fonts("AAAAAA+Consolas-Bold", dictionary! {}));
    let part = dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2" };
    change_font(&mut document, page, "DescendantFonts", vec![part.into()]);
    let found = model_in(&document, page).unwrap();
    assert_eq!(found.style.base_font, "Courier-Bold");
}

#[test]
fn a_font_with_no_part_to_read_goes_by_its_name() {
    for parts in [
        None,
        Some(Object::Null),
        Some(7.into()),
        Some(Object::Array(vec![])),
    ] {
        let (mut document, page) = two_texts(fonts("AAAAAA+Consolas-Bold", dictionary! {}));
        match parts {
            Some(parts) => change_font(&mut document, page, "DescendantFonts", parts),
            None => {
                font_of(&mut document, page).remove(b"DescendantFonts");
            }
        }
        let found = model_in(&document, page).unwrap();
        assert_eq!(found.style.base_font, "Courier-Bold");
    }
}

#[test]
fn a_descriptor_is_read_wherever_it_is() {
    let (mut document, page) = two_texts(fonts("CIDFont+F1", dictionary! {}));
    let angle = document.add_object(Object::Integer(-12));
    let descriptor = dictionary! { "Flags" => 4 | 2, "ItalicAngle" => angle };
    let descriptor = document.add_object(descriptor);
    let part = document.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "CIDFont+F1",
        "FontDescriptor" => descriptor,
    });
    let parts = document.add_object(Object::Array(vec![part.into()]));
    change_font(&mut document, page, "DescendantFonts", parts);
    let found = model_in(&document, page).unwrap();
    assert_eq!(found.style.base_font, "Times-Italic");
}

/// For a shell to draw the new text with, which is in another font.
#[test]
fn the_program_of_the_composite_font_is_not_told() {
    let (mut document, page) = two_texts(fonts("AAAAAA+ArialMT", dictionary! {}));
    let program = document.add_object(Stream::new(dictionary! {}, b"a font".to_vec()));
    let part = dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "AAAAAA+ArialMT",
        "FontDescriptor" => dictionary! { "FontFile2" => program },
    };
    change_font(&mut document, page, "DescendantFonts", vec![part.into()]);
    let found = model_in(&document, page).unwrap();
    assert_ne!(found.run.text, "next");
    assert!(found.program.is_none());
}

/// Whether text written with an encoding of its own is one: the first of
/// `cmaps`, each on top of the next.
fn is_a_model_with(cmaps: &[(Dictionary, &[u8])]) -> bool {
    let (mut document, page) = two_texts(fonts("AAAAAA+ArialMT", dictionary! {}));
    let mut below = None;
    for (dictionary, bytes) in cmaps.iter().rev() {
        let mut cmap = Stream::new(dictionary.clone(), bytes.to_vec());
        if let Some(below) = below {
            cmap.dict.set("UseCMap", below);
        }
        below = Some(document.add_object(cmap));
    }
    change_font(&mut document, page, "Encoding", below.expect("a CMap"));
    is_a_model(&document, page)
}

#[test]
fn vertical_writing_is_passed_over() {
    for (encoding, expected) in [
        ("Identity-H", true),
        ("Identity-V", false),
        ("UniJIS-UTF16-V", false),
        ("V", false),
        ("H", true),
    ] {
        let (mut document, page) = two_texts(fonts("AAAAAA+ArialMT", dictionary! {}));
        change_font(&mut document, page, "Encoding", encoding);
        assert_eq!(is_a_model(&document, page), expected, "{encoding}");
    }
    let mode = |mode: i64| dictionary! { "Type" => "CMap", "WMode" => mode };
    let none = || dictionary! { "Type" => "CMap" };
    assert!(is_a_model_with(&[(mode(0), b"")]));
    assert!(!is_a_model_with(&[(mode(1), b"")]));
    assert!(is_a_model_with(&[(none(), b"/WMode 0 def")]));
    assert!(!is_a_model_with(&[(none(), b"begincmap\n/WMode  1 def")]));
    assert!(!is_a_model_with(&[(none(), b""), (mode(1), b"")]));
    assert!(is_a_model_with(&[(mode(0), b""), (mode(1), b"")]));
}

/// Each on top of the other, and neither says which way it goes.
#[test]
fn encodings_that_go_round_end() {
    let (mut document, page) = two_texts(fonts("AAAAAA+ArialMT", dictionary! {}));
    let first = document.add_object(Object::Null);
    let second = Stream::new(dictionary! { "UseCMap" => first }, Vec::new());
    let second = document.add_object(second);
    let cmap = Stream::new(dictionary! { "UseCMap" => second }, Vec::new());
    document.objects.insert(first, cmap.into());
    change_font(&mut document, page, "Encoding", first);
    assert!(is_a_model(&document, page));
}

/// With no `/ToUnicode` the name is all there is to go by.
#[test]
fn a_font_of_signs_is_passed_over() {
    for (name, expected) in [
        ("AAAAAA+ArialMT", true),
        ("AAAAAA+Lexicon", true),
        ("AAAAAA+Wingdings-Regular", false),
        ("SymbolMT", false),
        ("BAAAAA+OpenSymbol", false),
        ("AAAAAA+MaterialIcons-Regular", false),
        ("AAAAAA+FontAwesome", false),
        ("AAAAAA+LexiconSans", true),
        ("AAAAAA+SiliconSans-Regular", true),
        ("AAAAAA+LexiconFont", true),
        ("AAAAAA+Materialicons-Regular", false),
        ("MATERIALICONS", false),
        ("iconfont", false),
        ("AAAAAA+IconFont-Regular", false),
    ] {
        let (document, page) = two_texts(fonts(name, dictionary! {}));
        assert_eq!(is_a_model(&document, page), expected, "{name}");
    }
}
