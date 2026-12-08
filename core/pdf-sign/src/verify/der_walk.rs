//! Just enough DER walking to find the signed attributes of a CMS value as
//! the signer encoded them.
//!
//! A signature covers the signed attributes' own bytes. Decoding them into a
//! `SET OF` and encoding again sorts the set, which changes those bytes when
//! the signer did not sort it, so the bytes are taken from the value itself.

/// One DER element: its tag byte, where its content starts and ends, and
/// where the whole element ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Element {
    tag: u8,
    start: usize,
    content: usize,
    end: usize,
}

/// The element starting at `offset` in `bytes`. Low-tag-number, definite
/// lengths only — what DER allows.
fn element(bytes: &[u8], offset: usize) -> Option<Element> {
    let tag = *bytes.get(offset)?;
    if tag & 0x1F == 0x1F {
        return None;
    }
    let first = *bytes.get(offset + 1)?;
    let (length, header) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7F);
        if count == 0 || count > 4 {
            return None;
        }
        let mut length = 0usize;
        for index in 0..count {
            length = (length << 8) | usize::from(*bytes.get(offset + 2 + index)?);
        }
        (length, 2 + count)
    };
    let content = offset + header;
    let end = content.checked_add(length)?;
    (end <= bytes.len()).then_some(Element {
        tag,
        start: offset,
        content,
        end,
    })
}

/// The children of a constructed element.
fn children(bytes: &[u8], parent: Element) -> Option<Vec<Element>> {
    let mut found = Vec::new();
    let mut offset = parent.content;
    while offset < parent.end {
        let child = element(bytes, offset)?;
        if child.end > parent.end {
            return None;
        }
        offset = child.end;
        found.push(child);
    }
    Some(found)
}

/// The DER bytes the only signer's signature covers: its `[0] IMPLICIT`
/// signed attributes re-tagged as the `SET OF` (0x31) RFC 5652 §5.4 hashes.
/// `None` when the value has no signed attributes, more than one signer, or
/// is not shaped like `ContentInfo { signedData, [0] SignedData }`.
pub(super) fn signed_attributes_der(cms: &[u8]) -> Option<Vec<u8>> {
    let content_info = element(cms, 0)?;
    let explicit = *children(cms, content_info)?.get(1)?;
    let signed_data = *children(cms, explicit)?.first()?;
    let signer_infos = *children(cms, signed_data)?.last()?;
    let [signer_info] = children(cms, signer_infos)?[..] else {
        return None;
    };
    // version, sid, digestAlgorithm, then [0] signedAttrs when present.
    let attributes = *children(cms, signer_info)?.get(3)?;
    if attributes.tag != 0xA0 {
        return None;
    }
    let mut der = cms[attributes.start..attributes.end].to_vec();
    der[0] = 0x31;
    Some(der)
}

/// The length of the DER value at the start of `bytes`, so the zero padding
/// after a CMS value in `/Contents` can be cut off. `None` when `bytes`
/// does not start with a definite-length element.
pub(super) fn leading_element_len(bytes: &[u8]) -> Option<usize> {
    element(bytes, 0).map(|element| element.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_long_lengths_are_read() {
        assert_eq!(leading_element_len(&[0x30, 0x01, 0x00, 0x00]), Some(3));
        let mut long = vec![0x04, 0x81, 0x80];
        long.extend([0; 0x80]);
        assert_eq!(leading_element_len(&long), Some(long.len()));
    }

    #[test]
    fn indefinite_and_truncated_lengths_are_refused() {
        assert_eq!(leading_element_len(&[0x30, 0x80, 0x00, 0x00]), None);
        assert_eq!(leading_element_len(&[0x30, 0x05, 0x00]), None);
        assert_eq!(leading_element_len(&[]), None);
    }

    #[test]
    fn garbage_has_no_signed_attributes() {
        assert_eq!(signed_attributes_der(&[0xDE, 0xAD, 0xBE, 0xEF]), None);
        assert_eq!(signed_attributes_der(&[]), None);
    }
}
