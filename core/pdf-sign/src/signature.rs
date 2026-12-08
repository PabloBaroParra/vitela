//! AcroForm signature dictionaries and serialized byte-range preparation.

use std::ops::Range;

use lopdf::{Dictionary, Object, ObjectId, Stream, StringFormat};
use pdf_save::{Clock, SystemClock};

use crate::appearance::{appearance_stream, text_string, validate_rect};
use crate::SignError;

/// Default number of DER bytes reserved for a detached CMS signature.
///
/// The PDF stores each byte as two hexadecimal characters, so this reserves
/// 32 KiB in the serialized file. Callers with unusually large certificate
/// chains can select a larger capacity through [`SignatureFieldBuilder`].
pub const DEFAULT_SIGNATURE_CAPACITY: usize = 16 * 1024;

const BYTE_RANGE_SLOT_WIDTH: usize = 10;
const BYTE_RANGE_SENTINEL: u64 = 9_999_999_999;
const BYTE_RANGE_MARKER: &[u8] = b"[0 9999999999 9999999999 9999999999]";
const CONTENTS_PREFIX: &[u8] = b"/Contents<";

/// The four integers stored in a PDF signature dictionary's `/ByteRange`.
///
/// The two covered regions are `[values[0], values[0] + values[1])` and
/// `[values[2], values[2] + values[3])`. The gap between them is the complete
/// hexadecimal `/Contents` string, including its angle brackets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ByteRange {
    values: [u64; 4],
}

impl ByteRange {
    /// Creates a byte range from the four integers stored in a PDF signature.
    #[must_use]
    pub const fn new(values: [u64; 4]) -> Self {
        Self { values }
    }

    /// Returns the four PDF `/ByteRange` integers.
    #[must_use]
    pub const fn values(self) -> [u64; 4] {
        self.values
    }
}

/// AcroForm field and signature dictionaries containing an unsigned value.
///
/// The field is a combined field/widget dictionary. Its `/V` entry is an
/// indirect-reference placeholder `(0, 0)`; the save layer replaces it with
/// the real object id assigned to `signature_dictionary`, then appends the
/// field to both `/AcroForm /Fields` and the page's `/Annots` array.
#[derive(Clone, Debug)]
pub struct SignaturePlaceholder {
    /// Combined `/FT /Sig` field and `/Subtype /Widget` annotation.
    pub field_dictionary: Dictionary,
    /// `/Type /Sig` value dictionary with `/ByteRange` and `/Contents` slots.
    pub signature_dictionary: Dictionary,
    /// Maximum number of DER signature bytes that fit in `/Contents`.
    pub contents_capacity: usize,
    /// The widget's `/AP /N` form for a visible signature; `None` for an
    /// invisible one. The save layer adds it as an object of its own and
    /// points the field's `/AP /N` at it.
    pub appearance: Option<Stream>,
}

/// Builder for an unsigned AcroForm signature field.
#[derive(Clone, Debug)]
pub struct SignatureFieldBuilder {
    name: String,
    page_object_id: ObjectId,
    rect: [f32; 4],
    contents_capacity: usize,
    appearance_lines: Vec<String>,
    reason: Option<String>,
    location: Option<String>,
}

impl SignatureFieldBuilder {
    /// Creates a signature widget using the default `/Contents` capacity.
    ///
    /// `rect` uses PDF coordinates `[x0, y0, x1, y1]`. An all-zero rectangle
    /// creates an invisible signature field.
    #[must_use]
    pub fn new(name: impl Into<String>, page_object_id: ObjectId, rect: [f32; 4]) -> Self {
        Self {
            name: name.into(),
            page_object_id,
            rect,
            contents_capacity: DEFAULT_SIGNATURE_CAPACITY,
            appearance_lines: Vec::new(),
            reason: None,
            location: None,
        }
    }

    /// The lines of text a visible signature shows inside its border, top
    /// to bottom. Ignored for an invisible (all-zero) rectangle.
    #[must_use]
    pub fn appearance_lines(mut self, lines: Vec<String>) -> Self {
        self.appearance_lines = lines;
        self
    }

    /// The signature dictionary's `/Reason` (PDF 32000-1 §12.8.1, Table 252).
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// The signature dictionary's `/Location` — where it was signed.
    #[must_use]
    pub fn location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }

    /// Overrides the maximum DER signature size reserved in `/Contents`.
    #[must_use]
    pub const fn contents_capacity(mut self, contents_capacity: usize) -> Self {
        self.contents_capacity = contents_capacity;
        self
    }

    /// Builds the field/widget and unsigned signature dictionaries.
    ///
    /// # Errors
    ///
    /// Returns [`SignError::InvalidPlaceholderCapacity`] when the requested
    /// `/Contents` capacity is zero, and [`SignError::InvalidSignatureRect`]
    /// when a rectangle that is not all zeros has no positive area.
    pub fn build(self) -> Result<SignaturePlaceholder, SignError> {
        if self.contents_capacity == 0 {
            return Err(SignError::InvalidPlaceholderCapacity);
        }
        let visible = self.rect != [0.0; 4];
        if visible {
            validate_rect(self.rect)?;
        }

        let mut signature_dictionary = Dictionary::new();
        signature_dictionary.set("Type", "Sig");
        signature_dictionary.set("Filter", "Adobe.PPKLite");
        signature_dictionary.set("SubFilter", "adbe.pkcs7.detached");
        signature_dictionary.set(
            "ByteRange",
            vec![
                Object::Integer(0),
                Object::Integer(BYTE_RANGE_SENTINEL as i64),
                Object::Integer(BYTE_RANGE_SENTINEL as i64),
                Object::Integer(BYTE_RANGE_SENTINEL as i64),
            ],
        );
        signature_dictionary.set(
            "Contents",
            Object::String(vec![0; self.contents_capacity], StringFormat::Hexadecimal),
        );
        // Unverified local-time hint (PDF 32000-1 §12.8.1, Table 252) — not a
        // TSA timestamp (explicitly out of scope, `docs/batch-digital-signature.md`),
        // just the same wall clock `pdf-save` already stamps `/ModDate` with,
        // so a viewer with no CMS `signingTime` attribute to fall back on (see
        // `cms::signed_attributes`) still has something to show.
        signature_dictionary.set("M", Object::string_literal(SystemClock.pdf_date_string()));
        if let Some(reason) = self.reason.as_deref().filter(|r| !r.is_empty()) {
            signature_dictionary.set("Reason", text_string(reason));
        }
        if let Some(location) = self.location.as_deref().filter(|l| !l.is_empty()) {
            signature_dictionary.set("Location", text_string(location));
        }

        let mut field_dictionary = Dictionary::new();
        field_dictionary.set("Type", "Annot");
        field_dictionary.set("Subtype", "Widget");
        field_dictionary.set("FT", "Sig");
        field_dictionary.set("T", Object::string_literal(self.name));
        field_dictionary.set(
            "Rect",
            self.rect.into_iter().map(Object::Real).collect::<Vec<_>>(),
        );
        field_dictionary.set("P", Object::Reference(self.page_object_id));
        field_dictionary.set("F", Object::Integer(4));
        field_dictionary.set("V", Object::Reference((0, 0)));

        let appearance = visible.then(|| appearance_stream(self.rect, &self.appearance_lines));

        Ok(SignaturePlaceholder {
            field_dictionary,
            signature_dictionary,
            contents_capacity: self.contents_capacity,
            appearance,
        })
    }
}

/// Serialized PDF prepared for digesting and later signature insertion.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedSignature {
    /// PDF bytes with the fixed-width `/ByteRange` values patched in place.
    pub bytes: Vec<u8>,
    /// The two signed byte regions surrounding `/Contents`.
    pub byte_range: ByteRange,
    /// Range of hexadecimal digits inside `/Contents`, excluding `<` and `>`.
    pub contents_hex_range: Range<usize>,
}

/// Locates one unsigned signature placeholder and patches its `/ByteRange`.
///
/// The builder writes three ten-digit sentinel integers. This function
/// replaces them with zero-padded offsets of the same width, so serialization
/// length and all previously calculated offsets remain unchanged.
///
/// # Errors
///
/// Returns [`SignError`] if the placeholder is absent or ambiguous, its
/// `/Contents` token does not match `contents_capacity`, or an offset exceeds
/// the ten-digit slots.
pub fn prepare_signature_bytes(
    mut bytes: Vec<u8>,
    contents_capacity: usize,
) -> Result<PreparedSignature, SignError> {
    if contents_capacity == 0 {
        return Err(SignError::InvalidPlaceholderCapacity);
    }

    let markers = matching_offsets(&bytes, BYTE_RANGE_MARKER);
    let marker_offset = match markers.as_slice() {
        [offset] => *offset,
        [] => return Err(SignError::PlaceholderNotFound),
        many => return Err(SignError::AmbiguousPlaceholder { count: many.len() }),
    };

    let search_start = marker_offset + BYTE_RANGE_MARKER.len();
    let contents_relative = find_subslice(&bytes[search_start..], CONTENTS_PREFIX)
        .ok_or(SignError::MalformedPlaceholder)?;
    let contents_open = search_start + contents_relative + CONTENTS_PREFIX.len() - 1;
    let hex_start = contents_open + 1;
    let hex_length = contents_capacity
        .checked_mul(2)
        .ok_or(SignError::MalformedPlaceholder)?;
    let hex_end = hex_start
        .checked_add(hex_length)
        .ok_or(SignError::MalformedPlaceholder)?;
    let contents_close = hex_end;

    if bytes.get(contents_close) != Some(&b'>')
        || bytes
            .get(hex_start..hex_end)
            .is_none_or(|hex| hex.iter().any(|byte| *byte != b'0'))
    {
        return Err(SignError::MalformedPlaceholder);
    }

    let second_offset = contents_close + 1;
    let range = ByteRange {
        values: [
            0,
            contents_open as u64,
            second_offset as u64,
            (bytes.len() - second_offset) as u64,
        ],
    };
    patch_byte_range(&mut bytes, marker_offset, range)?;

    Ok(PreparedSignature {
        bytes,
        byte_range: range,
        contents_hex_range: hex_start..hex_end,
    })
}

/// Writes a DER-encoded CMS signature into the reserved `/Contents`
/// placeholder of prepared PDF bytes (T-076).
///
/// The gap between the two `/ByteRange` regions must still hold the unsigned
/// placeholder: `<`, hexadecimal zeros, `>`. The signature is stored as
/// uppercase hexadecimal and the unused capacity keeps its zero padding —
/// trailing zero bytes are harmless because the DER value carries its own
/// length. Bytes covered by `byte_range` are never touched, so a digest
/// computed with [`crate::digest_byte_ranges`] before this call stays valid
/// for the returned bytes.
///
/// # Errors
///
/// - [`SignError::EmptySignature`] when `signature_der` is empty.
/// - [`SignError::InvalidByteRange`] when the ranges do not describe a
///   document that starts at offset zero, ends exactly at `doc_bytes.len()`,
///   and leaves a gap between the two regions.
/// - [`SignError::MalformedPlaceholder`] when the gap is not an unsigned
///   hexadecimal placeholder.
/// - [`SignError::SignatureTooLarge`] when the DER value does not fit the
///   reserved capacity.
pub fn append_signature_bytes(
    mut doc_bytes: Vec<u8>,
    byte_range: ByteRange,
    signature_der: &[u8],
) -> Result<Vec<u8>, SignError> {
    if signature_der.is_empty() {
        return Err(SignError::EmptySignature);
    }

    let [first_offset, first_length, second_offset, second_length] = byte_range.values();
    let invalid_range = || SignError::InvalidByteRange {
        byte_range,
        document_length: doc_bytes.len(),
    };
    let gap_start = first_offset
        .checked_add(first_length)
        .ok_or_else(invalid_range)?;
    let document_end = second_offset
        .checked_add(second_length)
        .ok_or_else(invalid_range)?;
    if first_offset != 0 || gap_start >= second_offset || document_end != doc_bytes.len() as u64 {
        return Err(invalid_range());
    }
    let gap_start = gap_start as usize;
    let gap_end = second_offset as usize;

    let hex_start = gap_start + 1;
    let hex_end = gap_end - 1;
    if doc_bytes[gap_start] != b'<'
        || doc_bytes[hex_end] != b'>'
        || doc_bytes[hex_start..hex_end]
            .iter()
            .any(|byte| *byte != b'0')
    {
        return Err(SignError::MalformedPlaceholder);
    }

    let capacity = (hex_end - hex_start) / 2;
    if signature_der.len() > capacity {
        return Err(SignError::SignatureTooLarge {
            signature_length: signature_der.len(),
            capacity,
        });
    }

    const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let hex = &mut doc_bytes[hex_start..hex_end];
    for (index, byte) in signature_der.iter().enumerate() {
        hex[2 * index] = HEX_DIGITS[usize::from(byte >> 4)];
        hex[2 * index + 1] = HEX_DIGITS[usize::from(byte & 0x0F)];
    }
    Ok(doc_bytes)
}

fn patch_byte_range(
    bytes: &mut [u8],
    marker_offset: usize,
    byte_range: ByteRange,
) -> Result<(), SignError> {
    if byte_range
        .values
        .into_iter()
        .any(|value| value > BYTE_RANGE_SENTINEL)
    {
        return Err(SignError::DocumentTooLarge {
            length: bytes.len(),
        });
    }

    let [_, first_length, second_offset, second_length] = byte_range.values;
    let replacement = format!(
        "[0 {first_length:0width$} {second_offset:0width$} {second_length:0width$}]",
        width = BYTE_RANGE_SLOT_WIDTH
    );
    let marker_end = marker_offset + BYTE_RANGE_MARKER.len();
    bytes[marker_offset..marker_end].copy_from_slice(replacement.as_bytes());
    Ok(())
}

fn matching_offsets(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut search_start = 0;
    while let Some(relative) = find_subslice(&haystack[search_start..], needle) {
        let offset = search_start + relative;
        offsets.push(offset);
        search_start = offset + needle.len();
    }
    offsets
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Serializes a one-object PDF containing an unsigned signature placeholder.
#[cfg(test)]
pub(crate) fn serialized_placeholder(capacity: usize) -> Vec<u8> {
    let placeholder = SignatureFieldBuilder::new("Signature_1", (1, 0), [0.0; 4])
        .contents_capacity(capacity)
        .build()
        .expect("test placeholder should build");
    let mut document = lopdf::Document::with_version("1.7");
    document.add_object(Object::Dictionary(placeholder.signature_dictionary));
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("test placeholder should serialize");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_uses_default_contents_capacity() {
        let placeholder = SignatureFieldBuilder::new("Signature_1", (1, 0), [0.0; 4])
            .build()
            .expect("default placeholder should build");

        assert_eq!(placeholder.contents_capacity, DEFAULT_SIGNATURE_CAPACITY);
    }

    #[test]
    fn builder_rejects_zero_contents_capacity() {
        let error = SignatureFieldBuilder::new("Signature_1", (1, 0), [0.0; 4])
            .contents_capacity(0)
            .build()
            .expect_err("zero capacity should fail");

        assert_eq!(error, SignError::InvalidPlaceholderCapacity);
    }

    #[test]
    fn builder_creates_combined_signature_widget() {
        let placeholder = SignatureFieldBuilder::new("Approval", (7, 0), [10.0, 20.0, 110.0, 60.0])
            .build()
            .expect("signature widget should build");

        assert_eq!(
            placeholder
                .field_dictionary
                .get(b"FT")
                .and_then(Object::as_name)
                .expect("field type should be a name"),
            b"Sig"
        );
    }

    #[test]
    fn builder_reserves_hexadecimal_zero_contents() {
        let placeholder = SignatureFieldBuilder::new("Signature_1", (1, 0), [0.0; 4])
            .contents_capacity(4)
            .build()
            .expect("signature placeholder should build");
        let contents = placeholder
            .signature_dictionary
            .get(b"Contents")
            .expect("signature dictionary should contain /Contents");

        assert_eq!(
            contents,
            &Object::String(vec![0; 4], StringFormat::Hexadecimal)
        );
    }

    #[test]
    fn builder_stamps_signature_dictionary_with_a_pdf_date_string() {
        let placeholder = SignatureFieldBuilder::new("Signature_1", (1, 0), [0.0; 4])
            .build()
            .expect("signature placeholder should build");
        let mod_date = placeholder
            .signature_dictionary
            .get(b"M")
            .expect("signature dictionary should contain /M")
            .as_str()
            .expect("/M should be a string");

        // Exact value is wall-clock time (see the `M` doc comment above), so
        // this only pins the format `pdf_save::SystemClock` guarantees —
        // `D:YYYYMMDDHHmmSSZ`, 17 bytes.
        assert!(mod_date.starts_with(b"D:"));
        assert_eq!(mod_date.len(), 17);
    }

    #[test]
    fn prepare_signature_bytes_patches_offsets_without_changing_length() {
        let original = serialized_placeholder(8);
        let original_length = original.len();

        let prepared = prepare_signature_bytes(original, 8)
            .expect("serialized placeholder should be prepared");

        assert_eq!(prepared.bytes.len(), original_length);
    }

    #[test]
    fn prepared_byte_range_excludes_complete_contents_token() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");
        let [first_offset, first_length, second_offset, second_length] =
            prepared.byte_range.values();

        assert_eq!(
            (first_offset, first_length, second_offset, second_length),
            (
                0,
                (prepared.contents_hex_range.start - 1) as u64,
                (prepared.contents_hex_range.end + 1) as u64,
                (prepared.bytes.len() - prepared.contents_hex_range.end - 1) as u64,
            )
        );
    }

    #[test]
    fn prepare_signature_bytes_rejects_missing_placeholder() {
        let error = prepare_signature_bytes(b"%PDF-1.7\n%%EOF".to_vec(), 8)
            .expect_err("missing placeholder should fail");

        assert_eq!(error, SignError::PlaceholderNotFound);
    }

    #[test]
    fn prepare_signature_bytes_rejects_multiple_placeholders() {
        let one = serialized_placeholder(8);
        let mut two = one.clone();
        two.extend_from_slice(&one);

        let error =
            prepare_signature_bytes(two, 8).expect_err("ambiguous placeholders should fail safely");

        assert_eq!(error, SignError::AmbiguousPlaceholder { count: 2 });
    }

    #[test]
    fn append_signature_bytes_writes_uppercase_hex_and_keeps_zero_padding() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");
        let hex_range = prepared.contents_hex_range.clone();

        let signed = append_signature_bytes(prepared.bytes, prepared.byte_range, &[0xAB, 0x01])
            .expect("two DER bytes should fit an eight-byte placeholder");

        assert_eq!(&signed[hex_range], b"AB01000000000000");
    }

    #[test]
    fn append_signature_bytes_never_touches_covered_regions() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");
        let [_, first_length, second_offset, _] =
            prepared.byte_range.values().map(|value| value as usize);
        let before = prepared.bytes.clone();

        let signed = append_signature_bytes(prepared.bytes, prepared.byte_range, &[0xFF; 8])
            .expect("a capacity-sized signature should fit");

        assert_eq!(
            (&signed[..first_length], &signed[second_offset..]),
            (&before[..first_length], &before[second_offset..])
        );
    }

    #[test]
    fn append_signature_bytes_rejects_empty_signature() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");

        let error = append_signature_bytes(prepared.bytes, prepared.byte_range, &[])
            .expect_err("an empty signature should fail");

        assert_eq!(error, SignError::EmptySignature);
    }

    #[test]
    fn append_signature_bytes_rejects_signature_over_capacity() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");

        let error = append_signature_bytes(prepared.bytes, prepared.byte_range, &[0xFF; 9])
            .expect_err("nine DER bytes should not fit an eight-byte placeholder");

        assert_eq!(
            error,
            SignError::SignatureTooLarge {
                signature_length: 9,
                capacity: 8,
            }
        );
    }

    #[test]
    fn append_signature_bytes_rejects_byte_range_past_document_end() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");
        let truncated = prepared.bytes[..prepared.bytes.len() - 1].to_vec();
        let truncated_length = truncated.len();

        let error = append_signature_bytes(truncated, prepared.byte_range, &[0xAB])
            .expect_err("a byte range past the document end should fail");

        assert_eq!(
            error,
            SignError::InvalidByteRange {
                byte_range: prepared.byte_range,
                document_length: truncated_length,
            }
        );
    }

    #[test]
    fn append_signature_bytes_rejects_an_already_signed_placeholder() {
        let prepared = prepare_signature_bytes(serialized_placeholder(8), 8)
            .expect("serialized placeholder should be prepared");
        let signed = append_signature_bytes(prepared.bytes, prepared.byte_range, &[0xAB])
            .expect("first signature should succeed");

        let error = append_signature_bytes(signed, prepared.byte_range, &[0xCD])
            .expect_err("signing the same placeholder twice should fail");

        assert_eq!(error, SignError::MalformedPlaceholder);
    }
}
