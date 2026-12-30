//! Edits of a word that a retyped or restyled one before it on its line has
//! pushed along (#961): the word that was chosen is changed, never an equal
//! one that was pushed to where it is shown.
//!
//! Each edit is held to the same edit made after a save, where every word is
//! where it is shown. The two equal words are told apart by their colours.

mod editing_session;

use editing_session::{Session, FIRST};
use lopdf::{dictionary, Object, Stream};
use pdf_document::{Arrange, Command, LineAnchor, PageId, Rect, StyledText, TextRun, TextRunLook};
use pdf_save::RecordError;

const RED: [f64; 3] = [1.0, 0.0, 0.0];
const BLUE: [f64; 3] = [0.0, 0.0, 1.0];
const PLAIN: TextRunLook = TextRunLook {
    bold: false,
    italic: false,
    underline: false,
    strike: false,
};
const BOLD: TextRunLook = TextRunLook {
    bold: true,
    ..PLAIN
};

/// `fa`, a red ` x` and a blue one, as one text, and a word far below.
fn line(state: &str) -> String {
    format!(
        "BT {state} /F1 12 Tf 40 200 Td (fa) Tj 1 0 0 rg ( x) Tj 0 0 1 rg ( x) Tj ET \
         0 g BT /F1 12 Tf 40 40 Td (far) Tj ET"
    )
}

/// One page painting `content`, with Helvetica and its bold.
fn file(content: &str) -> Vec<u8> {
    let font = |base: &str| {
        dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => base,
            "Encoding" => "WinAnsiEncoding",
        }
    };
    let mut doc = lopdf::Document::with_version("1.7");
    let pages = doc.new_object_id();
    let content = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
        "Resources" => dictionary! { "Font" => dictionary! {
            "F1" => font("Helvetica"), "F2" => font("Helvetica-Bold"),
        } },
    });
    let kids = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(kids));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

const PASSWORDS: (&str, &str) = ("open-test", "owner-test");

/// An open file, which may be a protected one: then nothing can be written in
/// memory to try an edit again.
fn open(bytes: Vec<u8>, protected: bool) -> Session {
    if !protected {
        return Session::open(bytes);
    }
    Session::unlocked(bytes, PASSWORDS)
}

fn session(content: &str, protected: bool) -> Session {
    let plain = Session::open(file(content));
    if !protected {
        return plain;
    }
    plain.protected(PASSWORDS)
}

/// The words shown that say `text`, from left to right.
fn words(session: &Session, text: &str) -> Vec<TextRun> {
    let mut runs = session.read().text_runs;
    runs.retain(|run| run.text == text);
    runs.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    runs
}

fn retype(item: TextRun, after: &str) -> Command {
    Command::ReplaceTextRunContent {
        item,
        after: after.to_string(),
    }
}

fn restyle(item: TextRun, to: TextRunLook) -> Command {
    Command::RestyleTextRun {
        item,
        from: PLAIN,
        to,
    }
}

fn up(item: TextRun) -> Command {
    let to = Rect {
        y: item.bbox.y + 50.0,
        ..item.bbox
    };
    Command::MoveTextRun { item, to }
}

type Edit = (&'static str, fn(TextRun) -> Command);

/// Every ordinary edit that names a run.
const EDITS: [Edit; 9] = [
    ("bold", |run| restyle(run, BOLD)),
    ("italic", |run| {
        let italic = TextRunLook {
            italic: true,
            ..PLAIN
        };
        restyle(run, italic)
    }),
    ("underline", |run| {
        let underline = TextRunLook {
            underline: true,
            ..PLAIN
        };
        restyle(run, underline)
    }),
    ("move", up),
    ("delete", Command::RemoveTextRun),
    ("retype", |run| retype(run, " yy")),
    ("batch bold", |run| Command::Batch(vec![restyle(run, BOLD)])),
    ("batch move", |run| Command::Batch(vec![up(run)])),
    ("batch delete", |run| {
        Command::Batch(vec![Command::RemoveTextRun(run)])
    }),
];

/// What pushes the words after `fa`.
const PUSHES: [Edit; 3] = [
    ("as far as the next", |run| retype(run, "fa x")),
    ("further", |run| retype(run, "fa to all")),
    ("bold", |run| restyle(run, BOLD)),
];

/// Everything the saved page paints: each text with its font, place and
/// colour, and each shape.
fn painted(session: &Session, protected: bool) -> Vec<String> {
    let saved = open(session.save(), protected);
    let content = saved.read();
    let page = saved.base.as_lopdf().get_pages()[&1];
    let offers = pdf_edit::text_style_offer(saved.base.as_lopdf(), page, &content.text_runs);
    let place = |bbox: Rect| {
        let hundredths = |at: f64| (at * 100.0).round() as i64;
        [bbox.x, bbox.y, bbox.width, bbox.height].map(hundredths)
    };
    let texts = (content.text_runs.iter().zip(offers.unwrap())).map(|(run, offer)| {
        let (font, fill) = (&run.resource_font_name, offer.style.fill_rgb);
        format!("{:?} {font} {:?} {fill:?}", run.text, place(run.bbox))
    });
    let shapes = (content.paths.iter()).map(|path| format!("shape {:?}", place(path.bbox)));
    let mut painted: Vec<String> = texts.chain(shapes).collect();
    painted.sort();
    painted
}

/// The word of `colour` on a page with nothing in the queue.
fn coloured(session: &Session, text: &str, colour: [f64; 3]) -> TextRun {
    let page = session.base.as_lopdf().get_pages()[&1];
    let words = words(session, text);
    let offers = pdf_edit::text_style_offer(session.base.as_lopdf(), page, &words).unwrap();
    let mut found = words.into_iter().zip(offers);
    let found = found.find(|(_, offer)| offer.style.fill_rgb == colour);
    found.expect("the word").0
}

/// What `edit` of the word of `colour` leaves once `push` is saved.
fn after_a_save(
    content: &str,
    push: fn(TextRun) -> Command,
    edit: fn(TextRun) -> Command,
    colour: [f64; 3],
) -> Vec<String> {
    let mut first = session(content, false);
    let fa = words(&first, "fa").remove(0);
    first.try_record(push(fa)).unwrap();
    let mut second = Session::open(first.save());
    let word = coloured(&second, " x", colour);
    second.try_record(edit(word)).unwrap();
    painted(&second, false)
}

#[test]
fn an_edit_of_a_pushed_word_goes_to_that_word() {
    for state in ["", "1 Tc", "3 Tw"] {
        let content = line(state);
        for (push_name, push) in PUSHES {
            for (name, edit) in EDITS {
                for (nth, colour) in [RED, BLUE].into_iter().enumerate() {
                    let case = format!("{state:?}, {push_name}, {name} {nth}");
                    let expected = after_a_save(&content, push, edit, colour);
                    let mut session = session(&content, false);
                    let fa = words(&session, "fa").remove(0);
                    session.try_record(push(fa)).unwrap();
                    let word = words(&session, " x").remove(nth);
                    session.try_record(edit(word)).expect(&case);
                    assert_eq!(painted(&session, false), expected, "{case}");
                }
            }
        }
    }
}

/// With nowhere to write the queue, the word takes it or it asks to save.
#[test]
fn in_a_protected_file_it_goes_to_that_word_or_asks_to_save() {
    let content = line("1 Tc");
    for (push_name, push) in PUSHES {
        let pushed = after_a_save(&content, push, |run| retype(run, " x"), BLUE);
        let untouched = painted(&session(&content, false), false);
        let blue = |painted: &[String]| painted.iter().find(|it| it.ends_with("1.0]")).cloned();
        assert_ne!(blue(&pushed), blue(&untouched), "{push_name} pushes");
        for (name, edit) in EDITS {
            for (nth, colour) in [RED, BLUE].into_iter().enumerate() {
                let case = format!("{push_name}, {name} {nth}");
                let mut session = session(&content, true);
                let fa = words(&session, "fa").remove(0);
                session.record_in_the_queue(push(fa)).unwrap();
                let before = (painted(&session, true), session.document.clone());
                let word = words(&session, " x").remove(nth);
                match session.record_in_the_queue(edit(word)) {
                    Ok(()) => {
                        let expected = after_a_save(&content, push, edit, colour);
                        assert_eq!(painted(&session, true), expected, "{case}");
                    }
                    Err(RecordError::SaveFirst | RecordError::Invalid(_)) => {
                        assert_eq!(session.document, before.1, "{case}");
                        assert_eq!(painted(&session, true), before.0, "{case}");
                    }
                    Err(other) => panic!("{case}: {other}"),
                }
            }
        }
    }
}

/// A retype that pushes nothing, an edit of the second word, and the retype
/// typed on: folded into the first, it would push the other word there.
///
/// Slanted text is written at a place of its own, which a retype after it
/// does not push: so it may also come out as with a save after every step.
#[test]
fn a_retype_typed_on_does_not_turn_a_later_edit_to_another_word() {
    // On its own, and as the edit of a block, which folds by other rules.
    for (protected, is_block) in [(false, false), (true, false), (false, true), (true, true)] {
        let retype_as = |run: TextRun, after: &str| match is_block {
            true => Command::Batch(vec![retype(run, after)]),
            false => retype(run, after),
        };
        for (name, edit) in EDITS {
            let case = format!("{protected} {is_block} {name}");
            let mut steps = session(&line(""), false);
            for (text, change) in [
                ("fa", (|run| retype(run, "fb")) as fn(TextRun) -> Command),
                (" x", edit),
                ("fb", |run| retype(run, "fa x")),
            ] {
                let word = words(&steps, text).pop().unwrap();
                steps.try_record(change(word)).unwrap();
                steps = Session::open(steps.save());
            }
            let expected = [
                after_a_save(&line(""), |run| retype(run, "fa x"), edit, BLUE),
                painted(&steps, false),
            ];
            let mut session = session(&line(""), protected);
            let record = |session: &mut Session, command| {
                if protected {
                    let recorded = session.record_in_the_queue(command);
                    recorded.map_err(|error| error.to_string())
                } else {
                    session.try_record(command)
                }
            };
            let fa = words(&session, "fa").remove(0);
            record(&mut session, retype_as(fa, "fb")).unwrap();
            let word = words(&session, " x").remove(1);
            record(&mut session, edit(word)).expect(&case);
            let before = painted(&session, protected);
            let fb = words(&session, "fb").remove(0);
            match record(&mut session, retype_as(fb, "fa x")) {
                Ok(()) => {
                    let painted = painted(&session, protected);
                    assert!(expected.contains(&painted), "{case}: {painted:#?}");
                }
                Err(_) if protected => assert_eq!(painted(&session, true), before, "{case}"),
                Err(error) => panic!("{case}: {error}"),
            }
        }
    }
}

/// A word with no equal on its line is refused nothing it took before: one
/// before the retyped word, one on a line of its own, and one that is not
/// moved by the retype.
#[test]
fn a_word_that_is_not_pushed_is_edited_in_the_queue() {
    let content = "BT /F1 12 Tf 40 200 Td (one) Tj ( fa) Tj ET \
                   BT /F1 12 Tf 150 200 Td (cell) Tj ET BT /F1 12 Tf 40 40 Td (far) Tj ET";
    for text in ["one", "cell", "far"] {
        for (name, edit) in EDITS {
            let mut session = session(content, true);
            let fa = words(&session, " fa").remove(0);
            session.record_in_the_queue(retype(fa, " fa x")).unwrap();
            let word = words(&session, text).remove(0);
            let edited = session.record_in_the_queue(edit(word));
            edited.unwrap_or_else(|error| panic!("{text} {name}: {error}"));
            assert_eq!(session.document.pending_edits.undo_depth(), 2);
            session.save();
        }
    }
}

/// The only word of its text cannot be taken for another, but where it is
/// shown there is nothing: what is accepted can be saved.
#[test]
fn the_only_word_pushed_takes_every_edit_and_is_saved() {
    let content = "BT /F1 12 Tf 40 200 Td (fa) Tj 1 0 0 rg ( x) Tj ET";
    for (push_name, push) in PUSHES {
        for (name, edit) in EDITS {
            let case = format!("{push_name}, {name}");
            let expected = after_a_save(content, push, edit, RED);
            for protected in [false, true] {
                let mut session = session(content, protected);
                let fa = words(&session, "fa").remove(0);
                session.record_in_the_queue(push(fa)).unwrap();
                let before = painted(&session, protected);
                let word = words(&session, " x").remove(0);
                if !protected {
                    session.try_record(edit(word)).expect(&case);
                    assert_eq!(painted(&session, false), expected, "{case}");
                } else if session.record_in_the_queue(edit(word)).is_ok() {
                    assert_eq!(painted(&session, true), expected, "{case}");
                } else {
                    assert_eq!(painted(&session, true), before, "{case}");
                }
            }
        }
    }
}

/// Cells of a table are texts of their own, which nothing pushes. Even where
/// a move leaves the order of the page telling nothing, equal ones are edited
/// in the queue.
#[test]
fn equal_cells_of_a_row_are_not_refused() {
    let content = "BT /F1 12 Tf 40 200 Td (fa) Tj ET 1 0 0 rg BT /F1 12 Tf 100 200 Td (0) Tj ET \
                   0 0 1 rg BT /F1 12 Tf 150 200 Td (0) Tj ET BT /F1 12 Tf 40 40 Td (far) Tj ET";
    for (name, edit) in EDITS {
        for nth in [0, 1] {
            let mut session = session(content, true);
            let far = words(&session, "far").remove(0);
            session.record_in_the_queue(up(far)).unwrap();
            let fa = words(&session, "fa").remove(0);
            session.record_in_the_queue(retype(fa, "fa x")).unwrap();
            let cell = words(&session, "0").remove(nth);
            let edited = session.record_in_the_queue(edit(cell));
            edited.unwrap_or_else(|error| panic!("{name} {nth}: {error}"));
            session.save();
        }
    }
}

/// Two equal words in one edit.
#[test]
fn both_equal_words_can_go_in_one_edit() {
    let batch = |session: &Session, edit: fn(TextRun) -> Command| {
        Command::Batch(words(session, " x").into_iter().map(edit).collect())
    };
    for (push_name, push) in PUSHES {
        for (name, edit) in EDITS.into_iter().take(5) {
            let case = format!("{push_name}, {name}");
            let mut first = session(&line(""), false);
            let fa = words(&first, "fa").remove(0);
            first.try_record(push(fa)).unwrap();
            let mut second = Session::open(first.save());
            for session in [&mut first, &mut second] {
                let command = batch(session, edit);
                session.try_record(command).expect(&case);
            }
            assert_eq!(painted(&first, false), painted(&second, false), "{case}");
        }
    }
}

/// A page that is not in the file yet has no other way to tell: the word
/// takes it, or the edit is refused.
#[test]
fn on_a_page_that_is_not_in_the_file_yet_it_is_that_word_or_none() {
    for (push_name, push) in PUSHES {
        for nth in [0, 1] {
            let mut session = session(&line("1 Tc"), false);
            let mut line = pdf_edit::Selection::default();
            for text in ["fa", " x"] {
                line.runs.extend(words(&session, text));
            }
            let insert = Command::insert_blank_page(
                &mut session.document,
                1,
                pdf_document::PageSize::A4,
                pdf_document::Orientation::Portrait,
            );
            let mut log = std::mem::take(&mut session.document.pending_edits);
            assert!(log.apply(&mut session.document, insert.unwrap()));
            session.document.pending_edits = log;
            let page = session.document.pages[1].id;
            session.paste(page, &line, 40.0, 300.0);
            let shown = |session: &Session, text: &str| {
                let mut runs = session.read_page(page).text_runs;
                runs.retain(|run| run.text == text);
                runs.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
                runs
            };
            let fa = shown(&session, "fa").remove(0);
            if session.try_record(push(fa)).is_err() {
                continue;
            }
            let word = shown(&session, " x").remove(nth);
            let deleted = session.try_record(Command::Batch(vec![Command::RemoveTextRun(word)]));
            let saved = Session::open(session.save());
            let runs = saved.read_page(PageId(1)).text_runs;
            let object = saved.base.as_lopdf().get_pages()[&2];
            let offers = pdf_edit::text_style_offer(saved.base.as_lopdf(), object, &runs);
            let mut left: Vec<[f64; 3]> = Vec::new();
            for (run, offer) in runs.iter().zip(offers.unwrap()) {
                if run.text == " x" {
                    left.push(offer.style.fill_rgb);
                }
            }
            let expected = match (deleted, nth) {
                (Err(_), _) => vec![RED, BLUE],
                (Ok(()), 0) => vec![BLUE],
                (Ok(()), _) => vec![RED],
            };
            assert_eq!(left, expected, "{push_name} {nth}");
            assert_eq!(session.read_page(FIRST).text_runs.len(), 4);
        }
    }
}

/// An underline turned bold, or a bold one turned regular, comes to push what
/// was edited after it: here by exactly one full stop.
#[test]
fn a_restyle_that_comes_to_push_does_not_turn_a_later_edit_to_another_word() {
    let look = |bold: bool, italic: bool, underline: bool| TextRunLook {
        bold,
        italic,
        underline,
        ..PLAIN
    };
    // The face of the word, which stop is moved, and the look given at last.
    for (face, nth, last) in [
        ("F1", 1, look(true, false, true)),
        ("F1", 1, look(true, true, true)),
        ("F1", 1, look(false, true, true)),
        ("F2", 0, look(false, false, true)),
        ("F2", 0, look(false, true, true)),
    ] {
        let native = look(face == "F2", false, false);
        let content = format!(
            "BT /{face} 12 Tf 40 200 Td (scion) Tj /F1 12 Tf 1 0 0 rg (.) Tj 0 0 1 rg (.) Tj ET"
        );
        let lined = TextRunLook {
            underline: true,
            ..native
        };
        for protected in [false, true] {
            let case = format!("{face} {last:?} {protected}");
            let mut session = session(&content, protected);
            let mut record = |command: fn(&Session, TextRunLook, TextRunLook) -> Command,
                              from: TextRunLook,
                              to: TextRunLook| {
                let command = command(&session, from, to);
                if protected {
                    session.record_in_the_queue(command).is_ok()
                } else {
                    session.try_record(command).is_ok()
                }
            };
            let restyled: fn(&Session, TextRunLook, TextRunLook) -> Command =
                |session, from, to| {
                    let item = words(session, "scion").remove(0);
                    Command::RestyleTextRun { item, from, to }
                };
            let moved: fn(&Session, TextRunLook, TextRunLook) -> Command = match nth {
                0 => |session, _, _| up(words(session, ".").remove(0)),
                _ => |session, _, _| up(words(session, ".").remove(1)),
            };
            assert!(record(restyled, native, lined), "{case}");
            assert!(record(moved, PLAIN, PLAIN), "{case}");
            assert!(record(restyled, lined, last) || protected, "{case}");
            // Whatever became of the look, the stop that was moved is the one.
            let saved = open(session.save(), protected);
            let height = |colour| coloured(&saved, ".", colour).bbox.y;
            let (chosen, other) = if nth == 0 { (RED, BLUE) } else { (BLUE, RED) };
            assert!(height(chosen) > height(other) + 40.0, "{case}");
        }
    }
}

/// One edit that retypes a word and deletes one it pushes: that very one goes,
/// or the edit is refused. So does one made after it, on its own.
#[test]
fn a_batch_that_pushes_what_it_names_goes_to_that_word_or_is_refused() {
    let left = |session: &Session| {
        let words = painted(session, false);
        let is_left = |colour: &str| {
            words
                .iter()
                .any(|it| it.contains("x\" F1") && it.ends_with(colour))
        };
        [is_left("[1.0, 0.0, 0.0]"), is_left("[0.0, 0.0, 1.0]")]
    };
    for after in ["fb", "fa x"] {
        for nth in [0, 1] {
            let mut session = session(&line(""), false);
            let fa = words(&session, "fa").remove(0);
            let word = words(&session, " x").remove(nth);
            let batch = vec![retype(fa, after), Command::RemoveTextRun(word)];
            let gone = [nth == 0, nth == 1];
            let expected = match session.record_in_the_queue(Command::Batch(batch)) {
                Ok(()) => gone.map(|gone| !gone),
                Err(_) => [true, true],
            };
            assert_eq!(left(&session), expected, "{after} {nth}");
            assert_eq!(expected == [true, true], after == "fa x", "{after} {nth}");
            if after == "fb" {
                let other = words(&session, " x").remove(0);
                session.try_record(Command::RemoveTextRun(other)).unwrap();
                assert_eq!(left(&session), [false, false], "{after} {nth}");
            }
        }
    }
}

/// The whole paragraph put to the right, or its lines further apart.
fn arranged(session: &Session, arrange: Arrange) -> Command {
    let mut runs = session.read().text_runs;
    runs.retain(|run| run.text != "far");
    Command::SetTextStyle {
        texts: runs.into_iter().map(StyledText::single).collect(),
        family: None,
        size: None,
        fill: None,
        letter_spacing: None,
        arrange: Some(arrange),
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    }
}

/// A paragraph with a word retyped, its line longer than the page shows: it
/// is arranged as long as it will be, with every word in it, and then the
/// pushed words can still be edited each on its own (#967).
#[test]
fn a_paragraph_with_pushed_words_is_arranged_as_it_will_be_saved() {
    let content = "BT /F1 12 Tf 15 TL 40 200 Td (fa) Tj 1 0 0 rg ( x) Tj 0 0 1 rg ( x) Tj 0 g \
         T* (the second line) Tj T* (end) Tj ET BT /F1 12 Tf 40 40 Td (far) Tj ET";
    let to_the_right = Arrange {
        align: Some(LineAnchor::Right.into()),
        leading: None,
    };
    let further_apart = Arrange {
        align: None,
        leading: Some(20.0),
    };
    let none: fn(TextRun) -> Command = |run| retype(run, "fa");
    for (push_name, push) in [("nothing", none), PUSHES[0], PUSHES[1]] {
        for arrange in [to_the_right, further_apart] {
            let mut expected = session(content, false);
            let fa = words(&expected, "fa").remove(0);
            expected.try_record(push(fa)).unwrap();
            expected = Session::open(expected.save());
            expected.try_record(arranged(&expected, arrange)).unwrap();

            for protected in [false, true] {
                let case = format!("{push_name}, {arrange:?}, {protected}");
                let mut session = session(content, protected);
                let fa = words(&session, "fa").remove(0);
                session.record_in_the_queue(push(fa)).unwrap();
                let command = arranged(&session, arrange);
                if protected {
                    session.record_in_the_queue(command).expect(&case);
                } else {
                    session.try_record(command).expect(&case);
                }
                assert_eq!(
                    painted(&session, protected),
                    painted(&expected, false),
                    "{case}"
                );
                // The page shown is that page too, pushed words and all.
                let saved = open(session.save(), protected).read().text_runs;
                for (shown, saved) in session.read().text_runs.iter().zip(&saved) {
                    assert_eq!(shown.text, saved.text, "{case}");
                    assert!(editing_session::close(shown.bbox, saved.bbox), "{case}");
                }

                for (nth, colour) in [RED, BLUE].into_iter().enumerate() {
                    let mut after = Session::open(expected.save());
                    let word = coloured(&after, " x", colour);
                    after.try_record(up(word)).unwrap();
                    let word = words(&session, " x").remove(nth);
                    let before = session.document.clone();
                    match session.record_in_the_queue(up(word)) {
                        Ok(()) => assert_eq!(
                            painted(&session, protected),
                            painted(&after, false),
                            "{case}"
                        ),
                        Err(RecordError::SaveFirst) => {}
                        Err(other) => panic!("{case}: {other}"),
                    }
                    session.document = before;
                }
            }
        }
    }
}

/// Made bold, the last word of a line is in a font of its own: next to
/// the lines and no part of them, which would slide over it. The same before
/// it is written as after.
#[test]
fn a_paragraph_with_a_word_made_bold_is_refused() {
    use pdf_edit::TextStyleRefusal::SharedLine;
    let content = "BT /F1 12 Tf 15 TL 40 200 Td (the first) Tj ( x) Tj T* (the second line) Tj ET";
    for protected in [false, true] {
        let mut queued = session(content, protected);
        let word = words(&queued, " x").remove(0);
        queued.record_in_the_queue(restyle(word, BOLD)).unwrap();
        let written = open(queued.save(), protected);
        for mut session in [queued, written] {
            let before = session.document.clone();
            let mut command = arranged(
                &session,
                Arrange {
                    align: None,
                    leading: Some(20.0),
                },
            );
            let Command::SetTextStyle { texts, .. } = &mut command else {
                unreachable!("a text style is one");
            };
            texts.retain(|text| text.runs().all(|run| run.text != " x"));
            let error = session.record_in_the_queue(command).unwrap_err();
            let why = pdf_save::text_style_refusal(&error);
            assert_eq!(why, Some(SharedLine), "{error}");
            assert_eq!(session.document, before);
        }
    }
}
