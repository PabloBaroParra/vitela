//! The visible face of a signature widget: a bordered box with a few lines
//! of text, drawn as the widget's `/AP /N` form XObject (PDF 32000-1
//! §12.5.5).
//!
//! The text is the caller's — a shell composes it in the user's language
//! (who signed, when, why) — and is set in the standard-14 Helvetica with
//! `/WinAnsiEncoding`, so no font program is embedded. A character WinAnsi
//! cannot spell is drawn as `?`: the appearance is a courtesy for the eye,
//! the CMS value is what a verifier checks.

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Object, Stream, StringFormat};

use crate::SignError;

/// Inner margin between the border and the text, in points.
const PADDING: f32 = 4.0;
/// Line height as a multiple of the font size.
const LEADING: f32 = 1.2;
/// Average Helvetica advance as a fraction of the font size — wide enough
/// that a line fitted with it does not overflow the box.
const AVERAGE_ADVANCE: f32 = 0.55;
/// The largest and smallest font sizes the text is fitted between.
const MAX_FONT_SIZE: f32 = 12.0;
const MIN_FONT_SIZE: f32 = 4.0;

/// Validates `rect` (`[x0, y0, x1, y1]` in PDF user space) as the box of a
/// visible signature: finite, with a positive width and height.
///
/// # Errors
///
/// [`SignError::InvalidSignatureRect`] otherwise.
pub(crate) fn validate_rect(rect: [f32; 4]) -> Result<(), SignError> {
    let [x0, y0, x1, y1] = rect;
    if rect.iter().all(|value| value.is_finite()) && x1 > x0 && y1 > y0 {
        Ok(())
    } else {
        Err(SignError::InvalidSignatureRect)
    }
}

/// The `/AP /N` stream of a visible signature of `rect`'s size showing
/// `lines`, top to bottom.
pub(crate) fn appearance_stream(rect: [f32; 4], lines: &[String]) -> Stream {
    let width = rect[2] - rect[0];
    let height = rect[3] - rect[1];
    let font_size = fitted_font_size(width, height, lines);

    let mut operations = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "RG",
            vec![Object::Real(0.15), Object::Real(0.25), Object::Real(0.55)],
        ),
        Operation::new("w", vec![Object::Real(1.0)]),
        Operation::new(
            "re",
            vec![
                Object::Real(0.5),
                Object::Real(0.5),
                Object::Real((width - 1.0).max(0.0)),
                Object::Real((height - 1.0).max(0.0)),
            ],
        ),
        Operation::new("S", vec![]),
        Operation::new("Q", vec![]),
    ];
    if !lines.is_empty() {
        operations.push(Operation::new("BT", vec![]));
        operations.push(Operation::new(
            "Tf",
            vec![Object::Name(b"F1".to_vec()), Object::Real(font_size)],
        ));
        operations.push(Operation::new(
            "rg",
            vec![Object::Real(0.1), Object::Real(0.1), Object::Real(0.1)],
        ));
        operations.push(Operation::new(
            "TL",
            vec![Object::Real(font_size * LEADING)],
        ));
        operations.push(Operation::new(
            "Td",
            vec![
                Object::Real(PADDING),
                Object::Real(height - PADDING - font_size),
            ],
        ));
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                operations.push(Operation::new("T*", vec![]));
            }
            operations.push(Operation::new(
                "Tj",
                vec![Object::String(win_ansi(line), StringFormat::Literal)],
            ));
        }
        operations.push(Operation::new("ET", vec![]));
    }
    let content = Content { operations }
        .encode()
        .expect("a content stream of plain operators always encodes");

    Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(width),
                Object::Real(height),
            ],
            "Resources" => dictionary! {
                "Font" => dictionary! {
                    "F1" => dictionary! {
                        "Type" => "Font",
                        "Subtype" => "Type1",
                        "BaseFont" => "Helvetica",
                        "Encoding" => "WinAnsiEncoding",
                    },
                },
            },
        },
        content,
    )
}

/// The largest size, up to [`MAX_FONT_SIZE`], at which every line fits the
/// box's width and all of them its height; never below [`MIN_FONT_SIZE`].
fn fitted_font_size(width: f32, height: f32, lines: &[String]) -> f32 {
    let inner_width = (width - 2.0 * PADDING).max(1.0);
    let inner_height = (height - 2.0 * PADDING).max(1.0);
    let longest = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let by_width = inner_width / (longest * AVERAGE_ADVANCE);
    let by_height = inner_height / (lines.len().max(1) as f32 * LEADING);
    by_width.min(by_height).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
}

/// `text` in WinAnsi (`/WinAnsiEncoding`): Latin-1 maps to itself, the
/// handful of Windows-1252 extras to their code points, the rest to `?`.
fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            ' '..='~' | '\u{A0}'..='\u{FF}' => c as u8,
            '€' => 0x80,
            '‚' => 0x82,
            '„' => 0x84,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '—' => 0x97,
            _ => b'?',
        })
        .collect()
}

/// `text` as a PDF text string (PDF 32000-1 §7.9.2.2): a literal when it is
/// plain ASCII, UTF-16BE with its byte-order mark otherwise.
pub(crate) fn text_string(text: &str) -> Object {
    if text.is_ascii() {
        Object::string_literal(text)
    } else {
        let mut bytes = vec![0xFE, 0xFF];
        bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        Object::String(bytes, StringFormat::Literal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(stream: &Stream) -> Vec<Operation> {
        Content::decode(&stream.content)
            .expect("appearance decodes")
            .operations
    }

    #[test]
    fn a_rect_needs_a_positive_finite_area() {
        assert!(validate_rect([10.0, 10.0, 110.0, 50.0]).is_ok());
        for rect in [
            [0.0; 4],
            [10.0, 10.0, 10.0, 50.0],
            [10.0, 50.0, 110.0, 10.0],
            [f32::NAN, 0.0, 10.0, 10.0],
            [0.0, 0.0, f32::INFINITY, 10.0],
        ] {
            assert_eq!(validate_rect(rect), Err(SignError::InvalidSignatureRect));
        }
    }

    #[test]
    fn the_appearance_is_a_form_the_size_of_the_box_with_helvetica() {
        let stream = appearance_stream([100.0, 200.0, 300.0, 260.0], &["Signed".into()]);
        let dict = &stream.dict;
        assert_eq!(dict.get(b"Subtype").unwrap().as_name().unwrap(), b"Form");
        let bbox: Vec<f32> = dict
            .get(b"BBox")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_float().unwrap())
            .collect();
        assert_eq!(bbox, vec![0.0, 0.0, 200.0, 60.0]);
        let font = dict
            .get(b"Resources")
            .and_then(Object::as_dict)
            .and_then(|r| r.get(b"Font"))
            .and_then(Object::as_dict)
            .and_then(|f| f.get(b"F1"))
            .and_then(Object::as_dict)
            .unwrap();
        assert_eq!(
            font.get(b"BaseFont").unwrap().as_name().unwrap(),
            b"Helvetica"
        );
        assert_eq!(
            font.get(b"Encoding").unwrap().as_name().unwrap(),
            b"WinAnsiEncoding"
        );
    }

    #[test]
    fn every_line_is_shown_in_order_in_win_ansi() {
        let lines = vec![
            "Firmado por José".to_string(),
            "Fecha: 7 dic 2026".to_string(),
        ];
        let stream = appearance_stream([0.0, 0.0, 200.0, 60.0], &lines);
        let shown: Vec<Vec<u8>> = decoded(&stream)
            .into_iter()
            .filter(|op| op.operator == "Tj")
            .map(|op| op.operands[0].as_str().unwrap().to_vec())
            .collect();
        assert_eq!(
            shown,
            vec![
                b"Firmado por Jos\xe9".to_vec(),
                b"Fecha: 7 dic 2026".to_vec()
            ]
        );
    }

    #[test]
    fn characters_win_ansi_lacks_become_question_marks() {
        assert_eq!(win_ansi("a€b日"), b"a\x80b?".to_vec());
    }

    #[test]
    fn the_font_shrinks_to_fit_a_small_box_and_never_grows_past_twelve() {
        let long = vec!["x".repeat(80)];
        assert!(fitted_font_size(120.0, 40.0, &long) < MAX_FONT_SIZE);
        assert_eq!(
            fitted_font_size(400.0, 200.0, &["short".to_string()]),
            MAX_FONT_SIZE
        );
        assert_eq!(fitted_font_size(10.0, 10.0, &long), MIN_FONT_SIZE);
    }

    #[test]
    fn text_strings_are_ascii_literals_or_utf16_with_a_bom() {
        assert_eq!(text_string("Approval").as_str().unwrap(), b"Approval");
        assert_eq!(
            text_string("Aprobación").as_str().unwrap()[..4],
            [0xFE, 0xFF, 0x00, b'A']
        );
    }
}
