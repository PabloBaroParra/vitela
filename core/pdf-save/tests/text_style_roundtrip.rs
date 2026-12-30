//! The size and the colour of text (#958) through the whole pipeline:
//! recorded, shown, saved, reopened and found again. After every step the
//! page the reader is shown is held to the page the save writes: text, box,
//! size and colour of every run.

#[path = "text_style_roundtrip/arrange.rs"]
mod arrange;
mod editing_session;
#[path = "text_style_roundtrip/family.rs"]
mod family;
#[path = "text_style_roundtrip/format.rs"]
mod format;
#[path = "text_style_roundtrip/format_after.rs"]
mod format_after;
#[path = "text_style_roundtrip/inherit.rs"]
mod inherit;
#[path = "text_style_roundtrip/inherit_composite.rs"]
mod inherit_composite;
#[path = "text_style_roundtrip/spacing.rs"]
mod spacing;

use editing_session::{raster, Session, FIRST};
use lopdf::{dictionary, Dictionary, Object, Stream};
use pdf_document::{Command, PageId, Rect, StyledText, TextRun, TextRunLook};
use pdf_edit::{MirrorAxis, Selection, TextStyleRefusal};
use pdf_save::ImportedSources;

const RED: [f64; 3] = [1.0, 0.0, 0.0];
const BLUE: [f64; 3] = [0.0, 0.0, 1.0];
const SECOND: PageId = PageId(1);
const HELLO: &[u8] = b"BT /F1 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET";
const PARAGRAPH: &[u8] = b"BT /F1 10 Tf 14 TL 40 200 Td (a first line of it) Tj \
    T* (a second line of) Tj T* (it) Tj ET BT /F1 10 Tf 40 40 Td (far) Tj ET";

fn fonts() -> Dictionary {
    let simple = |base: &str| {
        dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => base,
            "Encoding" => "WinAnsiEncoding",
        }
    };
    let widths: Vec<Object> = (32..127).map(|_| 600.into()).collect();
    let subset = dictionary! {
        "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Lato-Regular",
        "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 126,
        "Widths" => widths,
    };
    dictionary! {
        "F1" => simple("Helvetica"), "F3" => subset,
    }
}

/// A file of pages painting `contents`, each with `page` on top, and a
/// composite font `/F0` whose codes 1, 2 and 3 are A, B and
/// a space.
fn file(contents: &[&[u8]], shared: bool, page: Dictionary) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let map = b"/CIDInit /ProcSet findresource begin begincmap \
        1 begincodespacerange <0000> <FFFF> endcodespacerange \
        3 beginbfchar <0001> <0041> <0002> <0042> <0003> <0020> endbfchar endcmap";
    let map = doc.add_object(Stream::new(dictionary! {}, map.to_vec()));
    let descendant = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Kai",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"), "Supplement" => 0,
        },
        "DW" => 500, "W" => vec![1.into(), vec![700.into(), 300.into()].into()],
    });
    let mut fonts = fonts();
    fonts.set(
        "F0",
        dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Kai",
            "Encoding" => "Identity-H", "ToUnicode" => map,
            "DescendantFonts" => vec![descendant.into()],
        },
    );
    let resources = doc.add_object(dictionary! { "Font" => fonts });
    let pages = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let one = doc.add_object(Stream::new(dictionary! {}, contents[0].to_vec()));
    for content in contents {
        let stream = if shared {
            one
        } else {
            doc.add_object(Stream::new(dictionary! {}, content.to_vec()))
        };
        let mut sheet = page.clone();
        sheet.set("Type", "Page");
        sheet.set("Parent", pages);
        sheet.set("Contents", stream);
        sheet.set("Resources", resources);
        sheet.set("MediaBox", vec![0.into(), 0.into(), 300.into(), 300.into()]);
        kids.push(doc.add_object(sheet).into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn open(content: &[u8]) -> Session {
    Session::open(file(&[content], false, dictionary! {}))
}

fn run_on(session: &Session, page: PageId, text: &str) -> TextRun {
    let runs = session.read_page(page).text_runs;
    let found = runs.iter().find(|run| run.text == text);
    found
        .unwrap_or_else(|| panic!("no {text:?} in {runs:?}"))
        .clone()
}

fn run(session: &Session, text: &str) -> TextRun {
    run_on(session, FIRST, text)
}

/// Size and colour of `runs` as the reader is told them.
fn looks(session: &Session, runs: &[TextRun]) -> Vec<(f64, Option<[f64; 3]>)> {
    let selection = Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    let sources = ImportedSources::none();
    let offer = pdf_save::selection_offer_of(&session.document, &session.base, sources, &selection);
    let styles = offer.text.expect("the page tells").into_iter();
    styles
        .map(|offer| offer.style)
        .map(|style| (style.font_size, style.fill_known.then_some(style.fill_rgb)))
        .collect()
}

fn look(session: &Session, text: &str) -> (f64, Option<[f64; 3]>) {
    looks(session, &[run(session, text)])[0]
}

fn style(runs: Vec<TextRun>, size: Option<f64>, fill: Option<[f64; 3]>) -> Command {
    Command::SetTextStyle {
        texts: runs.into_iter().map(StyledText::single).collect(),
        family: None,
        size,
        fill,
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

fn set(session: &mut Session, texts: &[&str], size: Option<f64>, fill: Option<[f64; 3]>) {
    let runs = texts.iter().map(|text| run(session, text)).collect();
    let command = style(runs, size, fill);
    session.try_record(command).expect("the text takes it");
    agrees(session);
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-5
}

fn same(a: Rect, b: Rect) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

/// The page shown and the page saved, run for run.
fn agrees(session: &Session) {
    agrees_but(session, None);
}

/// [`agrees`], but for where `pushed` starts: the page shown does not move
/// the text after a retyped run, and the page saved does.
fn agrees_but(session: &Session, pushed: Option<&str>) {
    let saved = Session::open(session.save());
    for page in session.document.pages.iter().map(|page| page.id) {
        let shown = session.read_page(page);
        let written = saved.read_page(PageId(page.0));
        assert_eq!(shown.text_runs.len(), written.text_runs.len());
        for run in &shown.text_runs {
            let candidates: Vec<_> = (written.text_runs.iter())
                .filter(|other| {
                    let mut bbox = other.bbox;
                    if pushed == Some(run.text.as_str()) {
                        bbox.x = run.bbox.x;
                    }
                    other.text == run.text && same(bbox, run.bbox)
                })
                .collect();
            let [found] = candidates[..] else {
                panic!("{run:?} is not in {:?}", written.text_runs);
            };
            let (shown, written) = (
                looks(session, std::slice::from_ref(run)),
                looks(&saved, std::slice::from_ref(found)),
            );
            assert!(near(shown[0].0, written[0].0), "{shown:?} {written:?}");
            assert_eq!(shown[0].1, written[0].1);
        }
        for path in &shown.paths {
            assert!(
                written
                    .paths
                    .iter()
                    .any(|other| same(other.bbox, path.bbox)),
                "{path:?} is not in {:?}",
                written.paths
            );
        }
    }
}

fn baseline(run: &TextRun) -> f64 {
    run.bbox.y + run.bbox.height / 4.0
}

fn restyled(run: TextRun, to: TextRunLook) -> Command {
    Command::RestyleTextRun {
        item: run,
        from: TextRunLook::default(),
        to,
    }
}

#[test]
fn a_size_and_a_colour_are_shown_saved_and_found_again() {
    let contents: [&[u8]; 6] = [
        HELLO,
        b"q BT /F1 12 Tf 40 200 Td [(Hel) -20 (lo)] TJ ( world) Tj ET Q",
        b"BT /F1 1 Tf 12 0 0 12 40 200 Tm (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 14 TL 40 214 Td (Hello) ' ( world) Tj ET",
        b"BT /F1 12 Tf 14 TL 40 214 Td 1 2 (Hello) \" ( world) Tj ET",
        b"BT /F3 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET",
    ];
    for content in contents {
        let mut session = open(content);
        let (before, next) = (run(&session, "Hello"), run(&session, " world"));
        for (size, fill) in [
            (Some(20.0), None),
            (None, Some(RED)),
            (Some(9.0), Some(BLUE)),
        ] {
            set(&mut session, &["Hello"], size, fill);
        }
        assert_eq!(session.document.pending_edits.undo_depth(), 3);
        for session in [&session, &Session::open(session.save())] {
            let (size, fill) = look(session, "Hello");
            assert!(near(size, 9.0));
            assert_eq!(fill, Some(BLUE));
            let after = run(session, "Hello");
            assert!(near(after.bbox.x, before.bbox.x));
            assert!(near(baseline(&after), baseline(&before)));
            assert!(same(run(session, " world").bbox, next.bbox));
            assert_eq!(look(session, " world").1, Some([0.0; 3]));
        }
        for expected in [(20.0, RED), (20.0, [0.0; 3]), (12.0, [0.0; 3])] {
            session.undo();
            agrees(&session);
            assert_eq!(look(&session, "Hello").1, Some(expected.1));
            assert!(near(look(&session, "Hello").0, expected.0));
        }
        assert!(same(run(&session, "Hello").bbox, before.bbox));
        session.redo();
        agrees(&session);
        assert!(near(look(&session, "Hello").0, 20.0));
    }
}

#[test]
fn a_composite_font_is_measured_by_its_own_widths() {
    let mut session = open(b"BT /F0 12 Tf 40 200 Td <00010002> Tj <0001> Tj ET");
    set(&mut session, &["AB"], Some(24.0), Some(RED));
    assert!(near(run(&session, "AB").bbox.width, 24.0));
    assert!(near(run(&session, "A").bbox.x, 52.0));
}

/// The letters themselves, on the page pdfium draws: twice as high, and red.
#[test]
fn the_size_and_the_colour_are_painted() {
    let mut session = open(b"BT /F1 20 Tf 40 200 Td (HHH) Tj ET");
    let ink = |session: &Session| {
        let (width, _, pixels) = raster(session.save(), 0);
        let mut rows = std::collections::BTreeSet::new();
        let (mut red, mut dark) = (0, 0);
        for (at, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[1] < 100 {
                rows.insert(at / width);
                red += usize::from(pixel[0] > 150);
                dark += usize::from(pixel[0] < 100);
            }
        }
        (rows.len(), red, dark, *rows.last().unwrap())
    };
    let before = ink(&session);
    assert!(before.1 == 0 && before.2 > 20, "{before:?}");
    set(&mut session, &["HHH"], Some(40.0), Some(RED));
    let after = ink(&session);
    assert!(after.0.abs_diff(before.0 * 2) <= 1, "{before:?} {after:?}");
    assert!(
        after.1 > before.2 * 2 && after.2 == 0,
        "{before:?} {after:?}"
    );
    assert!(after.3.abs_diff(before.3) <= 1, "the baseline stays");
}

#[test]
fn a_paragraph_grows_from_its_first_line_in_one_step() {
    let mut session = open(PARAGRAPH);
    let lines = ["a first line of it", "a second line of", "it"];
    set(&mut session, &lines, Some(15.0), Some(RED));
    assert_eq!(session.document.pending_edits.undo_depth(), 1);
    let saved = Session::open(session.save());
    for (index, line) in lines.iter().enumerate() {
        let run = run(&saved, line);
        assert!(near(run.bbox.x, 40.0));
        assert!(near(baseline(&run), 200.0 - 21.0 * index as f64));
        assert_eq!(look(&saved, line).1, Some(RED));
    }
    assert!(near(baseline(&run(&saved, "far")), 40.0));
    let blocks = pdf_edit::group_text_paragraphs(&saved.read().text_runs);
    assert_eq!(blocks.len(), 2, "it is still one paragraph");
    session.undo();
    assert!(near(baseline(&run(&session, "it")), 172.0));
}

#[test]
fn turned_text_and_turned_pages_agree_too() {
    let contents: [&[u8]; 3] = [
        HELLO,
        b"BT /F1 12 Tf 0.866 0.5 -0.5 0.866 80 80 Tm (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 0 -1 1 0 80 200 Tm (Hello) Tj ( world) Tj ET",
    ];
    for content in contents {
        for rotate in [0, 90, 180, 270] {
            let page = dictionary! { "Rotate" => rotate };
            let mut session = Session::open(file(&[content], false, page));
            let next = run(&session, " world");
            set(&mut session, &["Hello"], Some(24.0), Some(RED));
            let size = look(&session, "Hello").0;
            assert!((size - 24.0).abs() < 1e-3, "{size}");
            assert!(same(run(&session, " world").bbox, next.bbox));
        }
    }
}

#[test]
fn a_page_sharing_its_content_changes_alone() {
    let mut session = Session::open(file(&[HELLO, HELLO], true, dictionary! {}));
    set(&mut session, &["Hello"], Some(30.0), Some(RED));
    let saved = Session::open(session.save());
    let other = run_on(&saved, SECOND, "Hello");
    assert!(near(looks(&saved, &[other])[0].0, 12.0));
    assert!(near(look(&saved, "Hello").0, 30.0));
}

type Edit = (&'static str, fn(&Session, TextRun) -> Command);

/// What is done to a run after its size and colour, and before.
const EDITS: [Edit; 5] = [
    ("move", |_, run| Command::MoveTextRun {
        to: Rect {
            x: run.bbox.x + 30.0,
            y: run.bbox.y - 90.0,
            ..run.bbox
        },
        item: run,
    }),
    ("retype", |_, run| Command::ReplaceTextRunContent {
        item: run,
        after: "Howdy".to_string(),
    }),
    ("bold", |_, run| {
        restyled(
            run,
            TextRunLook {
                bold: true,
                ..TextRunLook::default()
            },
        )
    }),
    ("underline", |_, run| {
        restyled(
            run,
            TextRunLook {
                underline: true,
                ..TextRunLook::default()
            },
        )
    }),
    ("delete", |_, run| Command::RemoveTextRun(run)),
];

/// The word that is not ` world`, whatever it says now.
fn word(session: &Session) -> Option<TextRun> {
    let runs = session.read().text_runs.into_iter();
    runs.into_iter().find(|run| run.text != " world")
}

#[test]
fn other_edits_of_the_run_go_after_it() {
    for (name, edit) in EDITS {
        for written_first in [false, true] {
            let mut session = open(HELLO);
            set(&mut session, &["Hello"], Some(24.0), Some(RED));
            if written_first {
                session = Session::open(session.save());
            }
            let command = edit(&session, run(&session, "Hello"));
            session
                .try_record(command)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let pushed = (name == "retype").then_some(" world");
            agrees_but(&session, pushed);
            match word(&session) {
                None => assert_eq!(name, "delete"),
                Some(run) => {
                    let look = looks(&session, &[run])[0];
                    assert!(near(look.0, 24.0), "{name}: {look:?}");
                    assert_eq!(look.1, Some(RED), "{name}");
                }
            }
            session.undo();
            agrees(&session);
            assert_eq!(look(&session, "Hello"), (24.0, Some(RED)), "{name}");
        }
    }
}

#[test]
fn it_goes_after_other_edits_of_the_run() {
    for (name, edit) in EDITS.into_iter().filter(|(name, _)| *name != "delete") {
        let pushed = (name == "retype").then_some(" world");
        for checkpoint in [false, true] {
            let mut session = open(HELLO);
            let command = edit(&session, run(&session, "Hello"));
            session
                .try_record(command)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let word = word(&session).unwrap();
            let command = style(vec![word.clone()], Some(24.0), Some(RED));
            if checkpoint {
                session.record_after_checkpoint(command);
            } else {
                session
                    .try_record(command)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            agrees_but(&session, pushed);
            let after = run(&session, &word.text);
            let look = looks(&session, std::slice::from_ref(&after))[0];
            assert!(near(look.0, 24.0), "{name}: {look:?}");
            assert_eq!(look.1, Some(RED));
            assert!(near(after.bbox.x, word.bbox.x) && near(baseline(&after), baseline(&word)));
            assert!(pdf_save::checkpoint::undo(&mut session));
            agrees_but(&session, pushed);
            assert!(same(run(&session, &word.text).bbox, word.bbox));
            assert!(pdf_save::checkpoint::redo(&mut session));
            agrees_but(&session, pushed);
        }
    }
}

/// A retype pushes the rest of its line along, which the page shown does not
/// know: that text is still told, and changed with the line it is in.
#[test]
fn a_line_with_a_word_retyped_takes_it_whole() {
    let mut session = open(HELLO);
    let retype = Command::ReplaceTextRunContent {
        item: run(&session, "Hello"),
        after: "A longer greeting".to_string(),
    };
    session.try_record(retype).unwrap();
    let runs = session.read().text_runs;
    assert_eq!(looks(&session, &runs).len(), 2);
    let command = style(runs, Some(18.0), Some(RED));
    session.try_record(command).expect("both take it");
    let saved = Session::open(session.save());
    let (first, next) = (run(&saved, "A longer greeting"), run(&saved, " world"));
    assert!(near(next.bbox.x, first.bbox.x + first.bbox.width));
    assert_eq!(looks(&saved, &[first, next]), [(18.0, Some(RED)); 2]);
}

/// The line under a run is a shape the reader can take, so it too has to be
/// where it is shown.
#[test]
fn a_line_under_the_run_is_shown_and_taken_where_it_is() {
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    let mut first = open(HELLO);
    let command = restyled(run(&first, "Hello"), underline);
    first.try_record(command).unwrap();
    let mut session = Session::open(first.save());
    let had = session.read().paths[0].bbox;
    set(&mut session, &["Hello"], Some(24.0), None);
    let line = session.read().paths[0].clone();
    assert!(near(line.bbox.width, 2.0 * had.width));
    let to = Rect {
        y: line.bbox.y - 50.0,
        ..line.bbox
    };
    session
        .try_record(Command::MovePath { item: line, to })
        .unwrap();
    agrees(&session);
    session.undo();
    session.undo();
    agrees(&session);
    assert!(same(session.read().paths[0].bbox, had));
}

/// A run mixed with a shape in one transform: the transform takes the shape,
/// the text stays, and both are still what is shown.
#[test]
fn a_mirror_beside_it_leaves_it_alone() {
    let mut session = open(b"BT /F1 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET 20 20 40 9 re f");
    set(&mut session, &["Hello"], Some(24.0), Some(RED));
    let content = session.read();
    let selection = Selection {
        paths: content.paths,
        ..Selection::default()
    };
    session.mirror(&selection, MirrorAxis::X);
    agrees(&session);
    assert_eq!(look(&session, "Hello"), (24.0, Some(RED)));
}

#[test]
fn text_that_was_just_added_or_copied_takes_it() {
    // Inserted, on the page of the file.
    let mut session = open(HELLO);
    let insert = Command::InsertTextRun(TextRun {
        id: pdf_document::ContentItemId(0),
        page: FIRST,
        bbox: Rect {
            x: 40.0,
            y: 100.0,
            width: 60.0,
            height: 12.0,
        },
        resource_font_name: "Helvetica".to_string(),
        font_kind: pdf_document::FontKind::Standard14,
        text: "new".to_string(),
    });
    session.try_record(insert).expect("inserts");
    let before = run(&session, "new");
    set(&mut session, &["new"], Some(30.0), Some(RED));
    assert_eq!(look(&session, "new"), (30.0, Some(RED)));
    assert!(near(run(&session, "new").bbox.x, before.bbox.x));

    // A copy on another page.
    let mut session = Session::open(file(&[HELLO, b""], false, dictionary! {}));
    let word = Selection {
        runs: vec![run(&session, "Hello")],
        ..Selection::default()
    };
    session.paste(SECOND, &word, 50.0, 50.0);
    let copy = run_on(&session, SECOND, "Hello");
    session
        .try_record(style(vec![copy], Some(30.0), Some(RED)))
        .expect("takes it");
    agrees(&session);
    let copy = run_on(&session, SECOND, "Hello");
    assert!(near(looks(&session, &[copy])[0].0, 30.0));
    assert!(near(look(&session, "Hello").0, 12.0), "the original stays");
}

/// Where no checkpoint may be taken the queue takes it, and every other edit
/// of the run after it.
#[test]
fn without_a_checkpoint_it_is_recorded_and_so_is_what_comes_after() {
    let mut session = open(HELLO);
    for (size, fill) in [(Some(20.0), None), (Some(30.0), None), (None, Some(RED))] {
        let command = style(vec![run(&session, "Hello")], size, fill);
        session
            .record_in_the_queue(command)
            .expect("the queue takes it");
        agrees(&session);
    }
    for (name, edit) in EDITS {
        let command = edit(&session, run(&session, "Hello"));
        session.record_in_the_queue(command).expect(name);
        assert_eq!(session.document.pending_edits.undo_depth(), 4, "{name}");
        agrees_but(&session, (name == "retype").then_some(" world"));
        match word(&session) {
            None => assert_eq!(name, "delete"),
            Some(word) => {
                assert_ne!(name, "delete");
                assert_eq!(looks(&session, &[word]), [(30.0, Some(RED))], "{name}");
            }
        }
        session.undo();
    }
}

#[test]
fn what_the_text_cannot_take_is_refused_by_name_and_records_nothing() {
    let mut session = open(b"BT 3 Tr /F1 12 Tf 40 200 Td (Hello) Tj ET");
    let command = style(vec![run(&session, "Hello")], Some(20.0), None);
    let error = session.record_in_the_queue(command).unwrap_err();
    assert_eq!(
        pdf_save::text_style_refusal(&error),
        Some(TextStyleRefusal::Invisible)
    );
    assert_eq!(session.document.pending_edits.undo_depth(), 0);
}

/// A letter the font lacks splits a retyped run in two once it is written:
/// both take the size, the second from where the first now ends.
#[test]
fn a_run_written_in_two_fonts_takes_it_in_all_of_them() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
    let mut session = Session::open(std::fs::read(path).unwrap());
    let text = "APERTURA: Dos hojas pequeñas";
    let runs = session.read().text_runs;
    let line = runs.iter().find(|run| run.text.starts_with("APERTURA"));
    let item = line.expect("the line").clone();
    let after = text.to_string();
    let retype = Command::ReplaceTextRunContent { item, after };
    session.try_record(retype).expect("retypes");
    let shown = run(&session, text);
    assert_eq!(looks(&session, std::slice::from_ref(&shown)).len(), 3);
    let corner = (shown.bbox.x, baseline(&shown));
    let command = style(vec![shown], Some(24.0), Some(RED));
    session.try_record(command).expect("all take it");
    let saved = Session::open(session.save());
    let parts = ["APERTURA: Dos hojas peque", "ñ", "as"].map(|text| run(&saved, text));
    let mut start = corner.0;
    for part in &parts {
        assert!(near(part.bbox.x, start) && near(baseline(part), corner.1));
        start += part.bbox.width;
    }
    assert_eq!(looks(&saved, &parts), [(24.0, Some(RED)); 3]);
    assert!(pdf_save::checkpoint::undo(&mut session));
    assert!(pdf_save::checkpoint::redo(&mut session));
    agrees(&session);
}

/// A blank page the session inserted has no checkpoint: what is on it is held
/// to the page the save will write.
#[test]
fn text_on_a_page_that_is_not_in_the_file_yet_takes_it() {
    let mut session = Session::open(file(&[HELLO, HELLO], false, dictionary! {}));
    let word = Selection {
        runs: vec![run(&session, "Hello")],
        ..Selection::default()
    };
    let size = pdf_document::PageSize::A4;
    let portrait = pdf_document::Orientation::Portrait;
    let insert = Command::insert_blank_page(&mut session.document, 2, size, portrait).unwrap();
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, insert));
    session.document.pending_edits = log;
    let page = session.document.pages[2].id;
    session.paste(page, &word, 50.0, 50.0);

    for (size, fill) in [(Some(30.0), Some(RED)), (Some(20.0), None)] {
        let copy = run_on(&session, page, "Hello");
        let corner = (copy.bbox.x, baseline(&copy));
        let command = style(vec![copy], size, fill);
        session.try_record(command).expect("takes it");
        let copy = run_on(&session, page, "Hello");
        assert!(near(copy.bbox.x, corner.0) && near(baseline(&copy), corner.1));
        let look = looks(&session, std::slice::from_ref(&copy))[0];
        assert!(near(look.0, size.unwrap()));
        assert_eq!(look.1, Some(RED));
        let saved = Session::open(session.save());
        let written = run_on(&saved, PageId(2), "Hello");
        assert!(same(written.bbox, copy.bbox));
        assert_eq!(looks(&saved, &[written])[0], look);
    }
}

/// One copy of a repeat changes; the others and the original do not.
#[test]
fn a_repeated_copy_changes_alone() {
    let blank: &[u8] = b"";
    let mut session = Session::open(file(&[HELLO, blank, blank], false, dictionary! {}));
    let word = Selection {
        runs: vec![run(&session, "Hello")],
        ..Selection::default()
    };
    let none = ImportedSources::none();
    let clip = pdf_save::checkpoint::copy_selection(&session, none, &word).unwrap();
    let (document, base) = (&mut session.document, &session.base);
    let pages = [SECOND, PageId(2)];
    pdf_save::record_repeat(document, base, none, FIRST, clip, &pages).expect("repeats");

    let copy = run_on(&session, SECOND, "Hello");
    session
        .try_record(style(vec![copy], Some(30.0), Some(RED)))
        .expect("takes it");
    agrees(&session);
    let sizes = |session: &Session| {
        [FIRST, SECOND, PageId(2)].map(|page| {
            looks(session, &[run_on(session, page, "Hello")])[0]
                .0
                .round()
        })
    };
    assert_eq!(sizes(&session), [12.0, 30.0, 12.0]);
    assert!(pdf_save::checkpoint::undo(&mut session));
    assert_eq!(sizes(&session), [12.0, 12.0, 12.0]);
}

/// Two equal words, one on the other: the one that was not asked for stays.
#[test]
fn one_of_two_equal_words_changes_alone() {
    for nth in [0, 1] {
        let mut session = open(
            b"0 0 1 rg BT /F1 12 Tf 40 200 Td (Same) Tj ET \
              0 1 0 rg BT /F1 12 Tf 40 200 Td (Same) Tj ET",
        );
        let word = session.read().text_runs[nth].clone();
        session
            .try_record(style(vec![word.clone()], Some(24.0), None))
            .expect("takes it");
        // Told apart by its size now, it goes on alone.
        let grown = session.read().text_runs[nth].clone();
        assert!(near(grown.bbox.height, 24.0));
        session.record_after_checkpoint(style(vec![grown], Some(30.0), None));
        let saved = Session::open(session.save());
        let words = looks(&saved, &saved.read().text_runs);
        let mut expected = [(12.0, Some(BLUE)), (12.0, Some([0.0, 1.0, 0.0]))];
        expected[nth].0 = 30.0;
        assert_eq!(words, expected);
    }
}

/// A protected file is written back under its own passwords.
#[test]
fn a_protected_file_takes_it() {
    let plain = open(HELLO);
    let (user, owner) = ("open-test", "owner-test");
    let source = pdf_save::SaveSource {
        document: &plain.document,
        base: &plain.base,
        original_bytes: Some(&plain.bytes),
        imported_sources: ImportedSources::none(),
    };
    let signatures = pdf_save::SignatureAcknowledgement::Unacknowledged;
    let bytes = pdf_save::protected_bytes(source, user, owner, signatures).expect("protects");
    let unlock = |bytes: Vec<u8>| {
        let (base, security) =
            pdf_manip::open_document_with_passwords_from_bytes(&bytes, user, owner).unwrap();
        Session {
            document: pdf_save::document_from_lopdf(&base, security).unwrap(),
            base,
            bytes,
            checkpoints: pdf_save::Checkpoints::default(),
        }
    };
    let mut session = unlock(bytes);
    for (size, fill) in [(Some(30.0), None), (Some(20.0), Some(RED))] {
        let command = style(vec![run(&session, "Hello")], size, fill);
        session.record_in_the_queue(command).expect("takes it");
    }
    let saved = unlock(session.save());
    assert_eq!(look(&saved, "Hello"), (20.0, Some(RED)));
    assert!(same(run(&saved, "Hello").bbox, run(&session, "Hello").bbox));
}

/// What is typed next is measured and drawn at the size the text has now,
/// not the one the file has.
#[test]
fn a_paragraph_wraps_at_the_size_it_was_given() {
    let lines = ["a first line of it", "a second line of", "it"];
    let mut session = open(PARAGRAPH);
    set(&mut session, &lines, Some(20.0), Some(RED));
    let runs: Vec<_> = lines.iter().map(|line| run(&session, line)).collect();
    let none = ImportedSources::none;
    let style = pdf_save::text_run_style_of(&session.document, &session.base, none(), &runs[0]);
    let style = style.unwrap().unwrap();
    assert!(near(style.font_size, 20.0));
    assert_eq!(style.fill_rgb, RED);

    let width = |runs: &[TextRun]| runs.iter().map(|run| run.bbox.width).fold(0.0, f64::max);
    let text = "a first line of it that goes on for quite a while longer than it did";
    let (document, base) = (&session.document, &session.base);
    let retype = pdf_save::retype_text_block_of(document, base, none(), &runs, text, false);
    let retype = retype.expect("measures").expect("a batch");
    session.try_record(retype).expect("retypes");
    let saved = Session::open(session.save());
    let mut after = saved.read().text_runs;
    after.retain(|run| run.text != "far");
    assert!(after.len() > 3, "{after:?}");
    assert!(width(&after) <= width(&runs) * 1.05, "{after:?}");
    for run in &after {
        assert_eq!(
            looks(&saved, std::slice::from_ref(run))[0],
            (20.0, Some(RED))
        );
        assert!(near(run.bbox.x, 40.0));
    }
    agrees(&session);
}

/// The sizes of the saved runs that say `text`, from left to right.
fn saved_sizes(session: &Session, text: &str) -> Vec<f64> {
    let saved = Session::open(session.save());
    let mut runs = saved.read().text_runs;
    runs.retain(|run| run.text == text);
    runs.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    looks(&saved, &runs).iter().map(|look| look.0).collect()
}

/// The shown runs that say `text`, from left to right.
fn shown_runs(session: &Session, text: &str) -> Vec<TextRun> {
    let mut runs = session.read().text_runs;
    runs.retain(|run| run.text == text);
    runs.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    runs
}

/// Two cells of a table say the same, one of them since it was retyped in
/// another font: that one is no longer what it is shown as, and the other is.
#[test]
fn a_retyped_cell_is_not_taken_for_an_equal_one_beside_it() {
    let cells = b"BT /F0 12 Tf 40 200 Td <0001> Tj ET BT /F0 12 Tf 200 200 Td <00010002> Tj ET";
    for (nth, expected) in [(0, [24.0, 12.0]), (1, [12.0, 24.0])] {
        let mut session = open(cells);
        let retype = Command::ReplaceTextRunWithInsertedFont {
            item: run(&session, "A"),
            after: "AB".to_string(),
        };
        session.try_record(retype).unwrap();
        let cell = shown_runs(&session, "AB").remove(nth);
        let told = looks(&session, std::slice::from_ref(&cell));
        assert!(near(told[0].0, 12.0));
        let command = style(vec![cell], Some(24.0), None);
        session.try_record(command).expect("the one named");
        assert_eq!(saved_sizes(&session, "AB"), expected, "{nth}");
    }
}

#[test]
fn a_pasted_cell_is_not_taken_for_an_equal_one_beside_it() {
    for (nth, expected) in [(0, [24.0, 12.0]), (1, [12.0, 24.0])] {
        let mut session = open(b"BT /F1 12 Tf 200 200 Td (Same) Tj ET");
        let own = run(&session, "Same");
        let selection = Selection {
            runs: vec![own.clone()],
            ..Selection::default()
        };
        session.paste(FIRST, &selection, 40.0, own.bbox.y + own.bbox.height);
        let cell = shown_runs(&session, "Same").remove(nth);
        assert!(near(cell.bbox.y, own.bbox.y));
        let command = style(vec![cell], Some(24.0), None);
        session.try_record(command).expect("the one named");
        assert_eq!(saved_sizes(&session, "Same"), expected, "{nth}");
    }
}

/// A retype pushes the first of two equal words to where the second is shown,
/// and the second on by as much.
#[test]
fn a_word_pushed_onto_the_place_of_its_equal_is_not_taken_for_it() {
    for (nth, expected) in [(0, [24.0, 12.0]), (1, [12.0, 24.0])] {
        let mut session = open(b"BT /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET");
        let retype = Command::ReplaceTextRunContent {
            item: run(&session, "aa"),
            after: "aa x".to_string(),
        };
        session.try_record(retype).unwrap();
        let word = shown_runs(&session, " x").remove(nth);
        let command = style(vec![word], Some(24.0), None);
        session.try_record(command).expect("the one named");
        assert_eq!(saved_sizes(&session, " x"), expected, "{nth}");
    }
}

/// Spacing is in how far a word is pushed and not in the box of the retyped
/// one: the only word it can be is told all the same.
#[test]
fn a_word_pushed_by_spaced_text_is_still_told() {
    let mut session = open(b"BT 3 Tw 1 Tc /F1 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET");
    let retype = Command::ReplaceTextRunContent {
        item: run(&session, "Hello"),
        after: "Hello to all".to_string(),
    };
    session.try_record(retype).unwrap();
    let command = style(vec![run(&session, " world")], Some(24.0), None);
    session.try_record(command).expect("takes it");
    assert_eq!(saved_sizes(&session, " world"), [24.0]);
}

/// The line under a resized run, mirrored and turned after it, is shown where
/// it is saved.
#[test]
fn the_line_under_a_resized_run_turns_from_where_it_is() {
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    let mut first = open(HELLO);
    let command = restyled(run(&first, "Hello"), underline);
    first.try_record(command).unwrap();
    let written = first.save();
    for by in [
        pdf_document::Affine::mirror_x(100.0),
        pdf_document::Affine {
            a: 0.8,
            b: 0.6,
            c: -0.6,
            d: 0.8,
            e: 90.0,
            f: 0.0,
        },
    ] {
        let mut session = Session::open(written.clone());
        set(&mut session, &["Hello"], Some(24.0), None);
        let line = session.read().paths[0].clone();
        let items = vec![pdf_document::TransformItem::Path(line)];
        let turn = Command::TransformContent { items, by };
        session.record_in_the_queue(turn).expect("turns");
        agrees(&session);
    }
}

/// What a shell asks before it lets an edit of a text change the line under
/// it, which may be locked.
#[test]
fn an_edit_names_the_lines_it_draws_again() {
    let look = |underline: bool, bold: bool| TextRunLook {
        underline,
        bold,
        ..TextRunLook::default()
    };
    let mut first = open(HELLO);
    let command = restyled(run(&first, "Hello"), look(true, false));
    first.try_record(command).unwrap();
    let mut session = Session::open(first.save());
    for pushed in [false, true] {
        let line = session.read().paths[0].clone();
        let (word, next) = (run(&session, "Hello"), run(&session, " world"));
        let to = Rect {
            y: 100.0,
            ..word.bbox
        };
        let restyle = |to: TextRunLook| Command::RestyleTextRun {
            item: word.clone(),
            from: look(true, false),
            to,
        };
        let cases = [
            (style(vec![word.clone()], Some(24.0), None), true),
            (
                style(vec![next.clone(), word.clone()], None, Some(RED)),
                true,
            ),
            (style(vec![next.clone()], Some(24.0), None), false),
            (Command::RemoveTextRun(word.clone()), true),
            (
                Command::Batch(vec![Command::RemoveTextRun(word.clone())]),
                true,
            ),
            (Command::RemoveTextRun(next.clone()), false),
            (
                Command::MoveTextRun {
                    item: word.clone(),
                    to,
                },
                true,
            ),
            (restyle(look(false, false)), true),
            (restyle(look(true, true)), false),
        ];
        for (command, has_line) in cases {
            let sources = ImportedSources::none();
            let lines =
                pdf_save::lines_redrawn_by(&session.document, &session.base, sources, &command);
            let expected = if has_line {
                vec![line.clone()]
            } else {
                Vec::new()
            };
            assert_eq!(lines, expected, "{pushed} {command:?}");
        }
        // The same with the queue holding a size: by where it is shown now.
        set(&mut session, &["Hello"], Some(20.0), None);
    }
}

/// A line pasted with its word is a shape like any other, which the word
/// leaves where it is; that of the word it was copied from still goes along.
#[test]
fn a_pasted_word_does_not_take_a_line_along() {
    let mut first = open(HELLO);
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    let command = restyled(run(&first, "Hello"), underline);
    first.try_record(command).unwrap();
    let mut session = Session::open(first.save());
    let own = session.read().paths;
    let selection = Selection {
        runs: vec![run(&session, "Hello")],
        paths: own.clone(),
        ..Selection::default()
    };
    session.paste(FIRST, &selection, 140.0, 209.0);
    for (word, expected) in shown_runs(&session, "Hello").into_iter().zip([own, vec![]]) {
        let command = style(vec![word], Some(24.0), None);
        let sources = ImportedSources::none();
        let found = pdf_save::lines_redrawn_by(&session.document, &session.base, sources, &command);
        assert_eq!(found, expected);
    }
}

const TWO_WORDS: &[u8] = b"BT /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET";
const BOLD: TextRunLook = TextRunLook {
    bold: true,
    italic: false,
    underline: false,
    strike: false,
};

/// [`open`], with a bold face of Helvetica beside it as `/F2`.
fn open_with_bold(content: &[u8]) -> Session {
    let bytes = file(&[content], false, dictionary! {});
    let mut doc = lopdf::Document::load_mem(&bytes).unwrap();
    let bold = dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
        "Encoding" => "WinAnsiEncoding",
    };
    for object in doc.objects.values_mut() {
        if let Ok(Object::Dictionary(fonts)) =
            (object.as_dict_mut()).and_then(|dict| dict.get_mut(b"Font"))
        {
            fonts.set("F2", bold.clone());
        }
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    Session::open(bytes)
}

fn retyped(session: &mut Session, text: &str, after: &str) {
    let retype = Command::ReplaceTextRunContent {
        item: run(session, text),
        after: after.to_string(),
    };
    session.try_record(retype).unwrap();
}

/// A word made bold in a face of its own is longer, and pushes the next.
#[test]
fn a_word_pushed_by_one_made_bold_takes_it() {
    for content in [
        HELLO,
        b"BT 1 Tc /F1 12 Tf 40 200 Td (Hello) Tj ( world) Tj ET",
    ] {
        let mut session = open_with_bold(content);
        let before = run(&session, " world");
        let bold = restyled(run(&session, "Hello"), BOLD);
        session.try_record(bold).unwrap();
        let pushed = run(&Session::open(session.save()), " world");
        assert!(pushed.bbox.x > before.bbox.x + 1.0, "a face of its own");
        assert!(near(look(&session, " world").0, 12.0), "it is offered");
        let command = style(vec![run(&session, " world")], Some(24.0), Some(RED));
        session.try_record(command).expect("takes it");
        assert!(near(look(&session, " world").0, 24.0));
        let saved = run(&Session::open(session.save()), " world");
        assert!(near(saved.bbox.x, pushed.bbox.x));
        assert!(near(saved.bbox.width, run(&session, " world").bbox.width));
        assert_eq!(saved_sizes(&session, " world"), [24.0]);
        assert_eq!(saved_sizes(&session, "Hello"), [12.0]);
    }
}

/// `Tc` and `Tw` are in how far a word is pushed: here as far as the first of
/// two equal ones is from the second.
#[test]
fn a_word_pushed_by_spacing_onto_its_equal_is_not_taken_for_it() {
    let contents: [&[u8]; 4] = [
        b"BT 1 Tc /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET",
        b"BT 3 Tw /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET",
        b"BT 2 Tc 3 Tw 80 Tz /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET",
        b"BT 1 Tc /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj 30 0 Td ( x) Tj ET",
    ];
    for content in contents {
        for after in ["aa x", "aa to all", "a"] {
            for (nth, expected) in [(0, [24.0, 12.0]), (1, [12.0, 24.0])] {
                let mut session = open(content);
                retyped(&mut session, "aa", after);
                let word = shown_runs(&session, " x").remove(nth);
                let command = style(vec![word], Some(24.0), None);
                session.try_record(command).expect("the one named");
                // As they are painted: the first may end up past the second.
                let saved = Session::open(session.save());
                let mut words = saved.read().text_runs;
                words.retain(|run| run.text == " x");
                let sizes: Vec<f64> = looks(&saved, &words).iter().map(|look| look.0).collect();
                assert_eq!(sizes, expected, "{after} {nth}");
            }
        }
    }
}

/// The same of any edit that is tried again once the queue is written: the
/// first word is then where the second is shown.
#[test]
fn a_pushed_word_edited_after_a_checkpoint_is_the_one_named() {
    let mut session = open_with_bold(TWO_WORDS);
    retyped(&mut session, "aa", "aa x");
    let word = shown_runs(&session, " x").remove(0);
    session.try_record(restyled(word, BOLD)).unwrap();
    let bold: Vec<bool> = shown_runs(&Session::open(session.save()), " x")
        .iter()
        .map(|run| run.resource_font_name == "F2")
        .collect();
    assert_eq!(bold, [true, false]);
}

/// A run moved is painted last, so the order of the page tells nothing: the
/// word named takes it, or none does.
#[test]
fn a_pushed_word_there_is_no_telling_from_its_equal_is_left_alone() {
    for spacing in ["", "1 Tc", "3 Tw"] {
        for (nth, expected) in [(0, [24.0, 12.0]), (1, [12.0, 24.0])] {
            let content = format!(
                "BT {spacing} /F1 12 Tf 40 200 Td (aa) Tj ( x) Tj ( x) Tj ET \
                 BT /F1 12 Tf 40 40 Td (far) Tj ET"
            );
            let mut session = open(content.as_bytes());
            let far = run(&session, "far");
            let to = Rect {
                y: far.bbox.y + 50.0,
                ..far.bbox
            };
            let moved = Command::MoveTextRun { item: far, to };
            session.try_record(moved).unwrap();
            retyped(&mut session, "aa", "aa x");
            let word = shown_runs(&session, " x").remove(nth);
            let command = style(vec![word], Some(24.0), None);
            let sizes = match session.try_record(command) {
                Ok(()) => expected,
                Err(_) => [12.0, 12.0],
            };
            assert_eq!(saved_sizes(&session, " x"), sizes, "{spacing} {nth}");
        }
    }
}

/// A watermark that says what a word does is written with the page and not
/// shown with it. Under the content it is painted before the first word, and
/// over it before one pasted since: neither is taken for the watermark.
#[test]
fn a_watermark_is_not_taken_for_an_equal_word() {
    use pdf_document::WatermarkLayer::{OverContent, UnderContent};
    for layer in [UnderContent, OverContent] {
        for moves in [false, true] {
            let mut session = open_with_bold(b"BT /F1 12 Tf 40 200 Td (DRAFT) Tj ET");
            let own = run(&session, "DRAFT");
            let selection = Selection {
                runs: vec![own.clone()],
                ..Selection::default()
            };
            let none = ImportedSources::none();
            let clip = pdf_save::checkpoint::copy_selection(&session, none, &selection).unwrap();
            let watermark = pdf_document::Watermark {
                pages: vec![FIRST],
                mark: pdf_document::WatermarkMark::Text {
                    text: "DRAFT".to_string(),
                    font_size: 48.0,
                    color: pdf_document::Color { r: 9, g: 9, b: 9 },
                },
                opacity: 1.0,
                rotation_degrees: 0.0,
                layer,
            };
            let mut log = std::mem::take(&mut session.document.pending_edits);
            assert!(log.apply(&mut session.document, Command::AddWatermark(watermark)));
            session.document.pending_edits = log;
            if layer == OverContent {
                session.paste_clip(FIRST, clip, 40.0, 60.0);
            } else {
                session.try_record(restyled(own, BOLD)).unwrap();
            }
            let held = session.read().text_runs.pop().expect("a word");
            let words = |session: &Session| {
                let saved = Session::open(session.save());
                let runs = saved.read().text_runs;
                let sizes = looks(&saved, &runs).into_iter().map(|look| look.0);
                (runs.iter().zip(sizes))
                    .map(|(run, size)| (run.bbox.x.round(), run.bbox.y.round(), size))
                    .collect::<Vec<_>>()
            };
            let mut expected = words(&session);
            let word = (expected.iter_mut())
                .filter(|(_, _, size)| *size == 12.0)
                .last()
                .expect("the word");
            let command = if moves {
                word.0 += 100.0;
                let to = Rect {
                    x: held.bbox.x + 100.0,
                    ..held.bbox
                };
                Command::MoveTextRun { item: held, to }
            } else {
                word.2 = 24.0;
                word.1 -= 3.0;
                style(vec![held], Some(24.0), None)
            };
            session.try_record(command).expect("the one named");
            let mut after = words(&session);
            for words in [&mut after, &mut expected] {
                words.sort_by(|a, b| a.partial_cmp(b).unwrap());
            }
            assert_eq!(after, expected, "{layer:?} {moves}");
        }
    }
}

/// A copy laid exactly over an equal word is told by its own colour.
#[test]
fn a_copy_over_an_equal_word_shows_its_own_look() {
    let mut session = open(
        b"BT /F1 12 Tf 40 200 Td (Same) Tj ET \
          1 0 0 rg BT /F1 12 Tf 40 100 Td (Same) Tj ET",
    );
    let [below, red] = &session.read().text_runs[..] else {
        panic!("two words");
    };
    let selection = Selection {
        runs: vec![red.clone()],
        ..Selection::default()
    };
    let top = below.bbox.y + below.bbox.height;
    session.paste(FIRST, &selection, below.bbox.x, top);
    let copy = session.read().text_runs.pop().expect("the copy");
    assert!(same(copy.bbox, below.bbox));
    assert_eq!(looks(&session, std::slice::from_ref(&copy))[0].1, Some(RED));
    assert_eq!(
        looks(&session, std::slice::from_ref(below))[0].1,
        Some([0.0; 3])
    );
    // And it is the copy that takes what the card then sets.
    let command = style(vec![copy], Some(24.0), Some(BLUE));
    session.try_record(command).expect("the copy takes it");
    let saved = Session::open(session.save());
    let runs = saved.read().text_runs;
    let expected = [
        (12.0, Some([0.0; 3])),
        (12.0, Some(RED)),
        (24.0, Some(BLUE)),
    ];
    assert_eq!(looks(&saved, &runs), expected);
}
