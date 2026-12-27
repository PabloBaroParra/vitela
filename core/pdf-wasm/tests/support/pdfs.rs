//! Small PDFs built in memory with lopdf, shared by the native unit tests
//! (`src/model.rs`) and the browser tests (`tests/engine.rs`).
//!
//! `gen-fixtures` is not used because it does not build for wasm32 (it pulls
//! in signing and certificate crates); these documents need nothing but
//! lopdf, which both targets already compile.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::content::{Content, Operation};
use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
use lopdf::{
    dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions, Stream,
};

pub const USER_PASSWORD: &str = "user-web-pass";
pub const OWNER_PASSWORD: &str = "owner-web-pass";

/// The baseline every line is drawn at, and its font size: what the tests
/// hit-test against.
pub const TEXT_X_PT: f32 = 72.0;
pub const TEXT_Y_PT: f32 = 700.0;
pub const FONT_SIZE_PT: f32 = 24.0;

/// A US Letter document with one page per entry, each showing that text in
/// Helvetica at ([`TEXT_X_PT`], [`TEXT_Y_PT`]).
pub fn text_document(pages: &[&str]) -> Vec<u8> {
    save(build(pages, 0))
}

/// A one-page document whose page carries `/Rotate rotation`.
pub fn rotated_document(rotation: i64) -> Vec<u8> {
    save(build(&["rotated"], rotation))
}

/// "Hello Vitela" encrypted with AES-128 under [`USER_PASSWORD`] and
/// [`OWNER_PASSWORD`], printable but **not** copyable: a user-password open
/// must refuse every text read.
pub fn restricted_document() -> Vec<u8> {
    let mut doc = build(&["Hello Vitela"], 0);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let version = EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: OWNER_PASSWORD,
        user_password: USER_PASSWORD,
        permissions: Permissions::PRINTABLE,
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

/// "Hello Vitela" encrypted with AES-128 under [`USER_PASSWORD`] and
/// [`OWNER_PASSWORD`], granting everything **but** printing: a user-password
/// open may read and copy it, and must refuse to print it.
pub fn unprintable_document() -> Vec<u8> {
    let mut doc = build(&["Hello Vitela"], 0);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let version = EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: OWNER_PASSWORD,
        user_password: USER_PASSWORD,
        permissions: Permissions::all() - Permissions::PRINTABLE,
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

/// A document like [`text_document`], encrypted with AES-128 under
/// [`USER_PASSWORD`] and [`OWNER_PASSWORD`] but granting everything: it needs
/// a password, and once opened its pages may be copied out (an import
/// source).
pub fn locked_document(pages: &[&str]) -> Vec<u8> {
    let mut doc = build(pages, 0);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let version = EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: OWNER_PASSWORD,
        user_password: USER_PASSWORD,
        permissions: Permissions::all(),
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

/// "Hello Vitela" encrypted with RC4 under an **empty** user password and
/// [`OWNER_PASSWORD`], printable but **not** copyable: it opens with no
/// prompt, and that open must still refuse every text read.
pub fn promptless_restricted_document() -> Vec<u8> {
    let mut doc = build(&["Hello Vitela"], 0);
    let version = EncryptionVersion::V2 {
        document: &doc,
        owner_password: OWNER_PASSWORD,
        user_password: "",
        key_length: 128,
        permissions: Permissions::PRINTABLE,
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

/// A 1x1 opaque PNG: the smallest real image a stamp decodes.
pub const PNG_1X1: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 207, 192, 0, 0, 3, 1, 1,
    0, 24, 221, 141, 176, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// What the note [`commented_document`] carries says, and who wrote it.
pub const FILE_NOTE: &str = "Check this figure";
pub const FILE_NOTE_AUTHOR: &str = "Ana";

/// Like [`text_document`], with a `/Text` note on the first page that the
/// file itself carries (a comment the session can read but not edit).
pub fn commented_document(pages: &[&str]) -> Vec<u8> {
    let mut doc = build(pages, 0);
    let first = *doc.get_pages().values().next().expect("a page");
    let note = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => vec![40.into(), 600.into(), 60.into(), 620.into()],
        "Contents" => Object::string_literal(FILE_NOTE),
        "T" => Object::string_literal(FILE_NOTE_AUTHOR),
    });
    doc.get_dictionary_mut(first)
        .expect("page dictionary")
        .set("Annots", vec![Object::Reference(note)]);
    save(doc)
}

/// Like [`text_document`], with a yellow `/Highlight` without an appearance
/// and a `/Link` on the first page, both the file's own.
pub fn linked_document() -> Vec<u8> {
    let mut doc = build(&["linked"], 0);
    let first = *doc.get_pages().values().next().expect("a page");
    let rect = || -> Object { vec![72.into(), 600.into(), 192.into(), 630.into()].into() };
    let highlight = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => rect(),
        "C" => vec![1.into(), 1.into(), 0.into()],
    });
    let link = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => rect(),
        "A" => dictionary! {
            "S" => "URI",
            "URI" => Object::string_literal("https://example.com/"),
        },
    });
    doc.get_dictionary_mut(first)
        .expect("page dictionary")
        .set("Annots", vec![highlight.into(), Object::Reference(link)]);
    save(doc)
}

/// Like [`text_document`], with a reviewed highlight on the first page: Ana's
/// yellow highlight, Ben's reply to it and the review state that settles it.
pub fn reviewed_document(pages: &[&str]) -> Vec<u8> {
    let mut doc = build(pages, 0);
    let first = *doc.get_pages().values().next().expect("a page");
    let rect = || -> Object { vec![40.into(), 600.into(), 60.into(), 620.into()].into() };
    let highlight = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => rect(),
        "C" => vec![1.into(), Object::Real(0.902), 0.into()],
        "Contents" => Object::string_literal("Check the totals"),
        "T" => Object::string_literal("Ana"),
        "CreationDate" => Object::string_literal("D:20261210090500Z"),
        "M" => Object::string_literal("D:20261213"),
    });
    let reply = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "IRT" => highlight,
        "Contents" => Object::string_literal("Fixed"),
        "T" => Object::string_literal("Ben"),
        "M" => Object::string_literal("D:20261211090500+01'00'"),
    });
    let state = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "IRT" => highlight,
        "StateModel" => "Review",
        "State" => "Completed",
        "Contents" => Object::string_literal("Completed set by Ben"),
        "T" => Object::string_literal("Ben"),
    });
    doc.get_dictionary_mut(first).expect("page dictionary").set(
        "Annots",
        vec![
            Object::Reference(highlight),
            Object::Reference(reply),
            Object::Reference(state),
        ],
    );
    save(doc)
}

/// The AcroForm interop fixture (`tests/fixtures/forms`, T-144), one US
/// Letter page written by reportlab: `full_name` (text, "Ada Lovelace"),
/// `notes` (multiline text, empty), `subscribe` (checkbox, checked), `plan`
/// (radio `basic`/`pro`, `pro` on), `country` (dropdown Argentina/Uruguay/
/// Chile, "Uruguay"), and a listbox the core does not model.
pub const ACROFORM: &[u8] =
    include_bytes!("../../../../tests/fixtures/forms/reportlab_acroform.pdf");

/// The compression corpus's scan (`tests/fixtures/compress`, T-197): one
/// US Letter page holding a 1700 x 2200 JPEG, far above every preset's DPI
/// ceiling, so `balanced` and `small` resample it.
pub const SCAN_200DPI: &[u8] =
    include_bytes!("../../../../tests/fixtures/compress/scan_200dpi.pdf");

/// A ReportLab paragraph in an embedded TrueType subset (Vera, with a
/// `/ToUnicode`; `tests/fixtures/content-edit`): a run whose font program
/// the file carries.
pub const EMBEDDED_FONT: &[u8] =
    include_bytes!("../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");

/// A document signed once (`tests/fixtures/signed`): a compressed save
/// would stop its signature from verifying.
pub const SIGNED: &[u8] = include_bytes!("../../../../tests/fixtures/signed/rsa2048_sha256.pdf");

/// The `/CreationDate` [`described_document`] carries.
pub const DESCRIBED_CREATED: &str = "D:20240102030405Z";

/// A one-page [`text_document`] whose `/Info` has a title, an author, a
/// creator and a creation date.
pub fn described_document() -> Vec<u8> {
    let mut doc = build(&["described"], 0);
    let info = doc.add_object(dictionary! {
        "Title" => Object::string_literal("Quarterly report"),
        "Author" => Object::string_literal("Ana"),
        "Creator" => Object::string_literal("Writer"),
        "CreationDate" => Object::string_literal(DESCRIBED_CREATED),
    });
    doc.trailer.set("Info", info);
    save(doc)
}

/// [`ACROFORM`] encrypted with AES-128 under [`USER_PASSWORD`] and
/// [`OWNER_PASSWORD`], printable only: a user-password open may read its
/// fields but not fill them in (no bit 6).
pub fn restricted_form() -> Vec<u8> {
    form_granting(Permissions::PRINTABLE)
}

/// [`ACROFORM`] encrypted like [`restricted_form`], granting the annotate
/// bit (6) but not modify-contents (4): a user-password open may fill its
/// fields in but not create, move, resize, rename or remove one (T-270).
pub fn fill_only_form() -> Vec<u8> {
    form_granting(Permissions::PRINTABLE | Permissions::ANNOTABLE)
}

fn form_granting(permissions: Permissions) -> Vec<u8> {
    let mut doc = Document::load_mem(ACROFORM).expect("the fixture parses");
    let file_id = Object::string_literal("pdf-wasm-form-id");
    doc.trailer.set("ID", vec![file_id.clone(), file_id]);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let version = EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: OWNER_PASSWORD,
        user_password: USER_PASSWORD,
        permissions,
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

/// The content stream of [`content_document`]: "Hello" and " world" on
/// one line, two stacked lines below them, a red 1x1 image painted 100 x 50
/// at (72, 500), a stroked rule and a filled box.
pub const CONTENT_STREAM: &[u8] = b"BT /F1 12 Tf 72 700 Td (Hello) Tj ( world) Tj ET \
BT /F1 12 Tf 72 650 Td (First line) Tj 0 -14 Td (Second line) Tj ET \
q 100 0 0 50 72 500 cm /Im1 Do Q \
72 400 m 272 400 l S \
300 300 100 50 re f";

/// A US Letter page painting `content` with `/F1` Helvetica (WinAnsi) and
/// `/Im1` a red 1x1 RGB image, whatever `content` uses of them.
pub fn content_document_with(content: &[u8]) -> Vec<u8> {
    content_pages_with(content, 1)
}

/// `pages` copies of the [`content_document`] page, each with its own
/// content stream.
pub fn content_document_pages(pages: usize) -> Vec<u8> {
    content_pages_with(CONTENT_STREAM, pages)
}

fn content_pages_with(content: &[u8], pages: usize) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let image_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 1,
            "Height" => 1,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
        },
        vec![255, 0, 0],
    ));
    let kids: Vec<Object> = (0..pages)
        .map(|_| {
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
            doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => content_id,
                "Resources" => dictionary! {
                    "Font" => dictionary! { "F1" => font_id },
                    "XObject" => dictionary! { "Im1" => image_id },
                },
            })
            .into()
        })
        .collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => kids.len() as i64,
            "Kids" => kids,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    save(doc)
}

/// One page of runs, an image and two paths: [`CONTENT_STREAM`].
pub fn content_document() -> Vec<u8> {
    content_document_with(CONTENT_STREAM)
}

/// One run whose second code (0x81) WinAnsi leaves undefined, so it reads
/// back with U+FFFD.
pub fn undecodable_document() -> Vec<u8> {
    content_document_with(b"BT /F1 12 Tf 72 700 Td (A\x81) Tj ET")
}

/// [`text_document`] encrypted with AES-128 under [`USER_PASSWORD`] and
/// [`OWNER_PASSWORD`], printable and copyable but **not** modifiable: a
/// user-password open may read its content but not edit it.
pub fn unmodifiable_document() -> Vec<u8> {
    let mut doc = build(&["Hello Vitela"], 0);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let version = EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: OWNER_PASSWORD,
        user_password: USER_PASSWORD,
        permissions: Permissions::PRINTABLE | Permissions::COPYABLE,
    };
    let state = EncryptionState::try_from(version).expect("encryption state");
    doc.encrypt(&state).expect("encrypt");
    save(doc)
}

fn build(pages: &[&str], rotation: i64) -> Document {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });

    let kids: Vec<Object> = pages
        .iter()
        .map(|text| {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), FONT_SIZE_PT.into()]),
                    Operation::new("Td", vec![TEXT_X_PT.into(), TEXT_Y_PT.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*text)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(
                dictionary! {},
                content.encode().expect("encode content"),
            ));
            let mut page = dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => content_id,
                "Resources" => resources_id,
            };
            if rotation != 0 {
                page.set("Rotate", rotation);
            }
            doc.add_object(page).into()
        })
        .collect();

    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    // Encryption keys derive from the file ID; a fixed one keeps the bytes
    // deterministic.
    let file_id = Object::string_literal("pdf-wasm-test-id");
    doc.trailer.set("ID", vec![file_id.clone(), file_id]);
    doc
}

fn save(mut doc: Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("save");
    bytes
}
