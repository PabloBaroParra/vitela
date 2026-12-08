//! The `/T` a new signature field gets, shared by every shell that signs.

use std::collections::HashSet;

/// `Signature_1`, `Signature_2`, … — the first such name no field in
/// `document` already has, so signing a signed document does not repeat a
/// `/T` in `/AcroForm /Fields`. Starts counting past the signature fields
/// there are, as the Linux shell does, and then skips any name that is still
/// taken.
#[must_use]
pub fn next_signature_field_name(document: &lopdf::Document) -> String {
    let mut signatures = 0;
    let mut taken = HashSet::new();
    for dictionary in document.objects.values().filter_map(|o| o.as_dict().ok()) {
        if let Ok(name) = dictionary.get(b"T").and_then(|t| t.as_str()) {
            taken.insert(String::from_utf8_lossy(name).into_owned());
        }
        if dictionary.get(b"FT").and_then(|ft| ft.as_name()).ok() == Some(b"Sig".as_slice()) {
            signatures += 1;
        }
    }
    (signatures + 1..)
        .map(|n| format!("Signature_{n}"))
        .find(|name| !taken.contains(name))
        .expect("an unbounded range always finds an unused name")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_fields(names: &[(&str, bool)]) -> lopdf::Document {
        let mut document = lopdf::Document::with_version("1.7");
        for (name, is_signature) in names {
            let mut field = lopdf::Dictionary::new();
            field.set("T", lopdf::Object::string_literal(*name));
            if *is_signature {
                field.set("FT", lopdf::Object::Name(b"Sig".to_vec()));
            }
            document.add_object(field);
        }
        document
    }

    #[test]
    fn the_first_signature_is_signature_1() {
        assert_eq!(next_signature_field_name(&with_fields(&[])), "Signature_1");
    }

    #[test]
    fn a_second_signature_counts_past_the_first() {
        let document = with_fields(&[("Signature_1", true)]);
        assert_eq!(next_signature_field_name(&document), "Signature_2");
    }

    #[test]
    fn a_name_another_field_already_has_is_skipped() {
        let document = with_fields(&[("Approval", true), ("Signature_2", false)]);
        assert_eq!(next_signature_field_name(&document), "Signature_3");
    }
}
