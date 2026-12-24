//! New text written in a look of its own (#974): font, size, colour, spacing
//! and slant, all of it in the command ([`TextPaint`]).
//!
//! [`crate::insert_text_run_like`] reads the look off a run of the page when
//! it is written, which is right for the lines a paragraph grows. Here the
//! text the look came from is somebody else's: it can be moved, retyped or
//! deleted before the save, and the new text has to stay as it was typed.

use lopdf::{dictionary, Document, Object, ObjectId};
use pdf_document::{Rect, TextPaint, TextRun};

use crate::edit::{format_decimals, format_number, literal_string, CORRECTION_DECIMALS};
use crate::encoding::fallback::{standard_font_info, Segment};
use crate::encoding::{resolve_font, FontInfo};
use crate::error::EditError;
use crate::insert::{
    add_resource, append_to_content, correction_matrix, ensure_standard_font_resource,
    fallback_font_resource_name_in, font_resource, owned_resources_snapshot,
    standard_font_dictionary,
};
use crate::parse::interpreter::text_box;
use crate::parse::matrix::Matrix;
use crate::parse::read_located_content;
use crate::style::{dictionary_at, PaintState};
use crate::watermark::free_name;

/// The line parameters a page starts with.
const FIRST_LINES: &[u8] = b"1 w 0 J 0 j 10 M [] 0 d ";

/// Appends `run` to the page, written in the font it names, which the page
/// has to have unless `paint` brings it, and with `paint`. A letter that font
/// lacks is written in its fallback face, as in any edit.
pub fn insert_painted_text(
    document: &mut Document,
    page_object: ObjectId,
    run: &TextRun,
    paint: &TextPaint,
) -> Result<(), EditError> {
    let (font, segments) = encoded(document, page_object, run, paint)?;
    if let Some(standard) = &paint.standard_font {
        ensure_standard_font_resource(document, page_object, &run.resource_font_name, standard)?;
    }
    let own = run.resource_font_name.as_str();
    let fallback = segments.iter().any(|segment| segment.fallback).then(|| {
        let resources = owned_resources_snapshot(document, page_object);
        fallback_font_resource_name_in(document, &resources, &font)
    });
    let placed = Matrix::from(paint.ctm).then(correction_matrix(document, page_object)?);

    let size = format_number(paint.font_size);
    let mut operators = format!("\nq {} cm ", numbers(placed)).into_bytes();
    // What `paint` does not say is as a page starts, not as this one ends.
    if read_located_content(document, page_object)?.ends_in_gs {
        let name = opaque_state(document, page_object)?;
        operators.extend_from_slice(format!("/{name} gs ").as_bytes());
    }
    operators.extend_from_slice(FIRST_LINES);
    operators.extend_from_slice(&paint.state);
    let text_matrix = numbers(Matrix::from(paint.text_matrix));
    operators.extend_from_slice(format!(" BT /{own} {size} Tf {text_matrix} Tm ").as_bytes());
    let mut current = own;
    for segment in &segments {
        let wanted = match (&fallback, segment.fallback) {
            (Some(fallback), true) => fallback.as_str(),
            _ => own,
        };
        if wanted != current {
            operators.extend_from_slice(format!("/{wanted} {size} Tf ").as_bytes());
            current = wanted;
        }
        operators.extend_from_slice(&literal_string(&segment.codes));
        operators.extend_from_slice(b" Tj ");
    }
    // Back in the font of the line: see `insert_text_run_like`.
    if current != own {
        operators.extend_from_slice(format!("/{own} {size} Tf ").as_bytes());
    }
    operators.extend_from_slice(b"ET Q\n");

    if let Some(name) = &fallback {
        ensure_standard_font_resource(document, page_object, name, font.fallback_base_font())?;
    }
    append_to_content(document, page_object, &operators)
}

/// The box [`insert_painted_text`] writes `run` into, as the page is read
/// again.
pub fn painted_text_bbox(
    document: &Document,
    page_object: ObjectId,
    run: &TextRun,
    paint: &TextPaint,
) -> Result<Rect, EditError> {
    let (font, segments) = encoded(document, page_object, run, paint)?;
    let fallback = standard_font_info(font.fallback_base_font(), &font.resource_name);
    let state = PaintState::read(&paint.state);
    let advance: f64 = (segments.iter())
        .map(|segment| {
            let font = if segment.fallback { &fallback } else { &font };
            let codes = &segment.codes;
            let spacing = state.char_spacing * font.glyph_count(codes) as f64
                + state.word_spacing * font.word_space_count(codes) as f64;
            (font.width_of(codes) * paint.font_size + spacing) * state.horizontal_scale
        })
        .sum();
    let transform = Matrix::from(paint.text_matrix).then(paint.ctm.into());
    Ok(text_box(transform, paint.font_size, 0.0, advance))
}

/// The name of a graphics state that shows all of what is painted, which the
/// page is given unless it has it.
fn opaque_state(document: &mut Document, page_object: ObjectId) -> Result<String, EditError> {
    let opaque = dictionary! {
        "Type" => "ExtGState", "ca" => 1, "CA" => 1, "BM" => "Normal", "SMask" => "None",
        "AIS" => false,
    };
    let resources = owned_resources_snapshot(document, page_object);
    let states = (resources.get(b"ExtGState").ok()).and_then(|all| dictionary_at(document, all));
    let there = states
        .iter()
        .flat_map(|all| all.iter())
        .find(|(_, state)| dictionary_at(document, state).is_some_and(|state| state == opaque));
    if let Some((name, _)) = there {
        return Ok(String::from_utf8_lossy(name).into_owned());
    }
    let name = free_name(document, &resources, b"ExtGState", "GSText");
    let opaque = Object::Dictionary(opaque);
    add_resource(document, page_object, b"ExtGState", &name, opaque)?;
    Ok(name)
}

/// The text of `run` in the codes of its font, which is also given.
fn encoded(
    document: &Document,
    page_object: ObjectId,
    run: &TextRun,
    paint: &TextPaint,
) -> Result<(FontInfo, Vec<Segment>), EditError> {
    let name = &run.resource_font_name;
    let standard = || paint.standard_font.as_deref().map(standard_font_dictionary);
    let missing = || EditError::FontResourceMissing {
        resource_font_name: name.clone(),
    };
    let dictionary = font_resource(document, page_object, name)
        .or_else(standard)
        .ok_or_else(missing)?;
    let font = resolve_font(document, &dictionary, name)?;
    let segments = font.encode_with_fallback(&run.text)?;
    Ok((font, segments))
}

/// A placement is written with as many digits as an image's: the box of a
/// long text is that much longer than what each letter is off by.
fn numbers(matrix: Matrix) -> String {
    [matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f]
        .map(|number| format_decimals(number, CORRECTION_DECIMALS))
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{document_with_content, helvetica_resources};
    use crate::parse::LocatedTextRun;
    use crate::text_model::text_model;
    use pdf_document::{PageId, Rotation};

    fn runs(document: &Document, page: ObjectId) -> Vec<LocatedTextRun> {
        read_located_content(document, page)
            .expect("readable page")
            .text_runs
    }

    /// `text` put at (100, 300) in the look of what is painted next to it.
    fn typed(content: &[u8], text: &str) -> (Document, ObjectId, TextRun, TextPaint) {
        let (document, page) = document_with_content(content, helvetica_resources());
        let at = (100.0, 300.0);
        let model = text_model(&document, page, PageId(0), Rotation::None, at, |_| true)
            .expect("readable page")
            .expect("a text to look like");
        let (run, paint) = model.at(&document, page, at, text).expect("it is measured");
        (document, page, run, paint)
    }

    fn close(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
            .iter()
            .all(|apart| apart.abs() < 1e-6)
    }

    /// Whatever the text next to it is painted under: the box told is the box
    /// found again, or no later edit would find the text.
    #[test]
    fn the_box_told_is_the_box_written() {
        let pages: [&[u8]; 6] = [
            b"BT /F1 12 Tf 1 0 0 rg 1.5 Tc 90 Tz 100 310 Td (Hello) Tj ET",
            b"q 0.24 0 0 0.24 0 0 cm BT /F1 1 Tf 50 0 0 50 416 1290 Tm (Hello) Tj ET Q",
            b"q 0.3333333333 0 0 0.3333333333 0 0 cm BT /F1 1 Tf 50 0 0 50 300 930 Tm 0.1 Tc \
              (Hello) Tj ET Q",
            b"q 1 0 0 -1 0 792 cm BT /F1 12 Tf 1 0 0 -1 100 480 Tm (Hello) Tj ET Q",
            b"BT /F1 12 Tf 1 0 0.2 1 100 310 Tm 3 Ts 7 Tw (Hello you) Tj ET",
            b"3 0 0 3 0 0 cm BT /F1 4 Tf 33 103 Td (Hello) Tj ET",
        ];
        for content in pages {
            let (mut document, page, run, paint) = typed(content, "a new word");
            insert_painted_text(&mut document, page, &run, &paint).expect("written");

            let runs = runs(&document, page);
            let new = &runs[1].run;
            assert_eq!(new.text, "a new word");
            assert!(close(new.bbox, run.bbox), "{:?} {:?}", new.bbox, run.bbox);
            assert!((run.bbox.y - 300.0).abs() < 1e-6, "{:?}", run.bbox);
        }
    }

    #[test]
    fn it_is_painted_as_the_text_it_is_like() {
        let (mut document, page, run, paint) = typed(
            b"0 0 1 RG 0.25 w BT /F1 12 Tf 1 0 0 rg 2 Tr 1.5 Tc 90 Tz 4 Tw 2 Ts 100 310 Td (Hello) Tj ET",
            "World",
        );
        insert_painted_text(&mut document, page, &run, &paint).expect("written");

        let runs = runs(&document, page);
        let look = |run: &LocatedTextRun| {
            crate::text_run_style(&document, page, &run.run).expect("a style")
        };
        assert_eq!(look(&runs[1]), look(&runs[0]));
        let state = String::from_utf8_lossy(&runs[1].paint_state).to_string();
        assert!(
            state.contains("0 0 1 RG") && state.contains("0.25 w"),
            "{state}"
        );
        // Those two are of the line, and not of the look.
        assert!(
            state.contains(" 0 Tw") && state.contains(" 0 Ts"),
            "{state}"
        );
        assert!((run.bbox.x - 100.0).abs() < 1e-9);
    }

    /// Nothing of the page is taken for granted: the state it ends in is not
    /// that of the new text.
    #[test]
    fn it_does_not_take_after_what_the_page_ends_in() {
        let (mut document, page, run, paint) = typed(
            b"BT /F1 12 Tf 1 0 0 rg 100 310 Td (Hello) Tj ET 0 g 5 Tw 5 Tc 3 Tr 2 0 0 2 9 9 cm",
            "a b",
        );
        insert_painted_text(&mut document, page, &run, &paint).expect("written");
        let new = &runs(&document, page)[1];
        assert!(close(new.run.bbox, run.bbox), "{:?}", new.run.bbox);
        let state = String::from_utf8_lossy(&new.paint_state).to_string();
        assert!(
            state.contains("1 0 0 rg") && state.contains(" 0 Tr"),
            "{state}"
        );
    }

    /// Neither the width of its lines nor what it lets through.
    #[test]
    fn it_does_not_take_after_the_lines_and_the_opacity_the_page_ends_in() {
        for (end, names) in [("8 w 1 J 1 j 3 M [4 2] 0 d", 0), ("/Faint gs", 1)] {
            let mut resources = helvetica_resources();
            let faint = dictionary! { "ca" => lopdf::Object::Real(0.2), "BM" => "Multiply" };
            resources.set("ExtGState", dictionary! { "Faint" => faint });
            let content = format!("BT /F1 12 Tf 2 Tr 100 310 Td (Hello) Tj ET {end}");
            let (mut document, page) = document_with_content(content.as_bytes(), resources);
            let at = (100.0, 300.0);
            let model = text_model(&document, page, PageId(0), Rotation::None, at, |_| true)
                .unwrap()
                .unwrap();
            for text in ["one", "two"] {
                let (run, paint) = model.at(&document, page, at, text).unwrap();
                insert_painted_text(&mut document, page, &run, &paint).expect("written");
            }

            let new = &runs(&document, page)[2];
            let state = String::from_utf8_lossy(&new.paint_state).to_string();
            let last = |operator: &str| {
                let all = crate::parse::tokenize(&new.paint_state).unwrap();
                let last = all.into_iter().rfind(|found| found.operator == operator)?;
                Some(new.paint_state[last.span].to_vec())
            };
            let resources = owned_resources_snapshot(&document, page);
            let states = resources.get(b"ExtGState").unwrap().as_dict().unwrap();
            assert_eq!(states.len(), 1 + names, "{states:?}");
            if names == 0 {
                assert_eq!(last("w").as_deref(), Some(&b"1 w"[..]), "{state}");
                assert_eq!(last("d").as_deref(), Some(&b"[] 0 d"[..]), "{state}");
                assert_eq!(last("gs"), None);
            } else {
                let name = String::from_utf8(last("gs").expect("a state")).unwrap();
                let name = name.trim_start_matches('/').trim_end_matches(" gs");
                let set = states.get(name.as_bytes()).unwrap().as_dict().unwrap();
                assert_eq!(set.get(b"ca").unwrap().as_float().unwrap(), 1.0, "{state}");
                assert_eq!(set.get(b"BM").unwrap().as_name().unwrap(), b"Normal");
            }
        }
    }

    /// Two runs on the page and one to the reader, whose box covers both.
    #[test]
    fn a_letter_the_font_lacks_is_in_the_box_too() {
        let resources = dictionary! { "Font" => dictionary! {
            "F1" => dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ABCDEF+Lato",
                "Encoding" => dictionary! { "Type" => "Encoding",
                    "Differences" => vec![97.into(), "a".into(), "b".into()] },
                "FirstChar" => 97, "LastChar" => 98,
                "Widths" => vec![500.into(), 600.into()],
                "FontDescriptor" => dictionary! {
                    "Type" => "FontDescriptor", "FontName" => "ABCDEF+Lato", "Flags" => 4,
                    "FontFile2" => lopdf::Object::Reference((900, 0)),
                },
            },
        } };
        let (mut document, page) =
            document_with_content(b"BT /F1 10 Tf 100 310 Td (ab) Tj ET", resources);
        let at = (100.0, 300.0);
        let model = text_model(&document, page, PageId(0), Rotation::None, at, |_| true)
            .unwrap()
            .unwrap();
        let (run, paint) = model.at(&document, page, at, "abñba").unwrap();
        insert_painted_text(&mut document, page, &run, &paint).expect("written");

        let runs = runs(&document, page);
        let texts: Vec<&str> = runs.iter().map(|run| run.run.text.as_str()).collect();
        assert_eq!(texts, ["ab", "ab", "ñ", "ba"]);
        let last = runs[3].run.bbox;
        assert!((last.x + last.width - run.bbox.x - run.bbox.width).abs() < 1e-6);
        assert_eq!(runs[2].run.resource_font_name, "VFb1.F1");

        let refused = model.at(&document, page, at, "漢").unwrap_err();
        assert!(
            matches!(refused, EditError::EncodingGap { .. }),
            "{refused:?}"
        );
    }

    #[test]
    fn a_font_the_page_does_not_have_is_an_error_and_writes_nothing() {
        let (mut document, page, run, paint) =
            typed(b"BT /F1 12 Tf 100 310 Td (Hello) Tj ET", "World");
        let run = TextRun {
            resource_font_name: "Gone".to_string(),
            ..run
        };
        let error = insert_painted_text(&mut document, page, &run, &paint).unwrap_err();
        assert!(
            matches!(error, EditError::FontResourceMissing { .. }),
            "{error:?}"
        );
        assert_eq!(runs(&document, page).len(), 1);
    }
}
