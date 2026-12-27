//! PDF text-string encoding shared by every writer that stores user-typed
//! text in a PDF dictionary (document info, annotation `/Contents`, ...).

use lopdf::{Object, StringFormat};

/// Encodes a PDF text string per ISO 32000-2 §7.9.2.2 (batch decision 7):
/// PDFDocEncoding when the text fits, UTF-16BE with a leading `FE FF`
/// byte-order mark otherwise. There is no error path: UTF-16BE covers all of
/// Unicode, so every `String` a user can type is representable one way or
/// the other.
///
/// "Fits" is deliberately conservative — printable ASCII (0x20-0x7E) only,
/// the exact range `pdf_manip::document`'s own decoder documents as the part
/// of PDFDocEncoding it (and this function) treats as unambiguous. Real
/// PDFDocEncoding also covers most of Latin-1's upper half, but remaps
/// 0x18-0x1F and 0x80-0x9F to typographic marks Latin-1 does not have at
/// those code points — writing a Latin-1 byte there on the assumption that
/// PDFDocEncoding agrees would silently corrupt the text on any reader that
/// implements the encoding correctly. Falling back to UTF-16BE for anything
/// outside the safe range costs a few extra bytes; it never costs
/// correctness.
pub fn encode_pdf_text_string(text: &str) -> Vec<u8> {
    if text.chars().all(|c| c.is_ascii() && !c.is_ascii_control()) {
        return text.as_bytes().to_vec();
    }

    let mut bytes = vec![0xFE, 0xFF];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    bytes
}

/// [`encode_pdf_text_string`] wrapped as a literal-string `lopdf::Object`,
/// ready to `set` on a dictionary.
pub fn pdf_text_string_object(text: &str) -> Object {
    Object::String(encode_pdf_text_string(text), StringFormat::Literal)
}

/// Decodes text a person wrote (a comment, a signing reason) from a PDF
/// text string, or `None` when `object` is not a string or is malformed.
///
/// `lopdf::decode_text_string`, but for two things lopdf 0.45 gets wrong:
/// it drops the tab, line feed and carriage return PDFDocEncoding defines
/// (ISO 32000-1 Annex D.2), which joins the lines of a text, and it leaves
/// the UTF-8 byte-order mark in the result.
pub fn decode_pdf_text(object: &Object) -> Option<String> {
    let bytes = object.as_str().ok()?;
    if let Some(utf8) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(utf8.to_vec()).ok();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return lopdf::decode_text_string(object).ok();
    }
    // lopdf keeps its PDFDocEncoding table private, so the other bytes go
    // through it one at a time: a single byte is never a byte-order mark.
    let mut text = String::with_capacity(bytes.len());
    for &byte in bytes {
        match byte {
            b'\t' | b'\n' | b'\r' => text.push(char::from(byte)),
            _ => {
                text.push_str(&lopdf::decode_text_string(&Object::string_literal(vec![byte])).ok()?)
            }
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_keeps_tabs_and_line_breaks_in_every_encoding() {
        let text = "a\tb\nc\rd\r\ne";
        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend_from_slice(text.as_bytes());
        for bytes in [text.into(), encode_pdf_text_string(text), utf8] {
            assert_eq!(
                decode_pdf_text(&Object::string_literal(bytes)).as_deref(),
                Some(text)
            );
        }
    }

    #[test]
    fn decoding_any_other_byte_matches_lopdf() {
        for byte in (0..=u8::MAX).filter(|byte| !matches!(byte, b'\t' | b'\n' | b'\r')) {
            let object = Object::string_literal(vec![b'a', byte, b'b']);
            assert_eq!(
                decode_pdf_text(&object),
                lopdf::decode_text_string(&object).ok(),
                "byte {byte:#04x}"
            );
        }
    }

    #[test]
    fn a_byte_order_mark_after_a_line_break_is_plain_text() {
        let object = Object::string_literal(vec![b'\n', 0xFE, 0xFF, b'a']);
        assert_eq!(decode_pdf_text(&object).as_deref(), Some("\nþÿa"));
    }

    #[test]
    fn decoding_something_other_than_a_string_is_none() {
        assert_eq!(decode_pdf_text(&Object::Integer(1)), None);
    }

    #[test]
    fn printable_ascii_is_written_verbatim() {
        assert_eq!(encode_pdf_text_string("Report 1"), b"Report 1");
    }

    #[test]
    fn non_ascii_becomes_utf16_be_with_a_bom() {
        assert_eq!(
            encode_pdf_text_string("Ñ€"),
            vec![0xFE, 0xFF, 0x00, 0xD1, 0x20, 0xAC]
        );
    }

    #[test]
    fn control_characters_force_utf16_be() {
        assert_eq!(&encode_pdf_text_string("a\u{1f}")[..2], &[0xFE, 0xFF]);
    }
}
