//! The underline and strikethrough of a run are shapes of the page, and an
//! edit of the run takes them along when it is saved. Until then the page has
//! to be shown without the ones that go, and with the others where they will
//! be: a line that is still listed can be picked and edited, and is not there.

mod editing_session;

use editing_session::{Session, FIRST};
use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, PathItem, Rect, Restack, StyledText, TextRun, TextRunLook};
use pdf_edit::Selection;

const PLAIN: TextRunLook = TextRunLook {
    bold: false,
    italic: false,
    underline: false,
    strike: false,
};
const BOTH: TextRunLook = TextRunLook {
    underline: true,
    strike: true,
    ..PLAIN
};

fn one_page(content: &[u8]) -> Vec<u8> {
    page_in(content, &["Helvetica"])
}

/// A page with `fonts` as `F1` and so on. The bold one of a font that is there
/// too is used as it is, wider, and not drawn from the plain one.
fn page_in(content: &[u8], fonts: &[&str]) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages = doc.new_object_id();
    let content = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
    let mut resources = lopdf::Dictionary::new();
    for (at, name) in fonts.iter().enumerate() {
        let font = dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => *name,
            "Encoding" => "WinAnsiEncoding",
        };
        resources.set(format!("F{}", at + 1), font);
    }
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content,
        "Resources" => dictionary! { "Font" => resources },
    });
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// Two words with both lines each and a filled box, all in the file.
fn lined() -> Session {
    let mut session = Session::open(one_page(
        b"300 300 50 20 re f BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -40 Td (world) Tj ET",
    ));
    for word in ["Hello", "world"] {
        let item = run(&session, word);
        let (from, to) = (PLAIN, BOTH);
        let underline = Command::RestyleTextRun { item, from, to };
        session.try_record(underline).expect("draws the lines");
    }
    let session = Session::open(session.save());
    assert_eq!(count(&session), 5);
    session
}

fn run(session: &Session, text: &str) -> TextRun {
    let runs = session.read_page(FIRST).text_runs;
    let found = runs.iter().find(|run| run.text == text);
    found.unwrap_or_else(|| panic!("no {text:?}")).clone()
}

/// How many shapes the page is shown with. [`Session::record`] and
/// [`Session::undo`] hold them to the ones the save writes, box for box.
fn count(session: &Session) -> usize {
    session.read().paths.len()
}

fn moved(session: &Session, word: &str) -> Command {
    let item = run(session, word);
    let to = Rect {
        x: item.bbox.x + 40.0,
        y: item.bbox.y - 200.0,
        ..item.bbox
    };
    Command::MoveTextRun { item, to }
}

fn removed(session: &Session, word: &str) -> Command {
    Command::RemoveTextRun(run(session, word))
}

/// The two lines of `word`, by where they are.
fn lines_of(session: &Session, word: &str) -> Vec<PathItem> {
    let bbox = run(session, word).bbox;
    let mut lines = session.read().paths;
    lines.retain(|line| (line.bbox.x - bbox.x).abs() < 1.0 && (line.bbox.y - bbox.y).abs() < 20.0);
    assert_eq!(lines.len(), 2);
    lines
}

#[test]
fn the_lines_of_a_deleted_word_go_with_it() {
    let mut session = lined();
    let kept = lines_of(&session, "world");
    session.record(removed(&session, "Hello"));
    assert_eq!(count(&session), 3);
    assert_eq!(lines_of(&session, "world"), kept);
    session.undo();
    assert_eq!(count(&session), 5);
    session.redo();
    assert_eq!(count(&session), 3);
}

#[test]
fn deleting_several_words_at_once_takes_the_lines_of_each() {
    let mut session = lined();
    let words = ["Hello", "world"].map(|word| removed(&session, word));
    session.record(Command::Batch(words.to_vec()));
    assert_eq!(count(&session), 1);
}

#[test]
fn the_lines_of_a_moved_word_are_shown_where_it_went() {
    let mut session = lined();
    let ids = |session: &Session| -> Vec<_> {
        let paths = session.read().paths;
        paths.iter().map(|path| path.id).collect()
    };
    let before = ids(&session);
    session.record(moved(&session, "Hello"));
    assert_eq!(ids(&session), before, "the same shapes, elsewhere");
    lines_of(&session, "Hello");
    session.record(moved(&session, "Hello"));
    session.record(removed(&session, "Hello"));
    assert_eq!(count(&session), 3);
}

#[test]
fn a_line_taken_off_is_no_longer_shown() {
    let mut session = lined();
    let to = TextRunLook {
        strike: false,
        ..BOTH
    };
    let (item, from) = (run(&session, "Hello"), BOTH);
    session.record(Command::RestyleTextRun { item, from, to });
    assert_eq!(count(&session), 4);
}

/// Taken off and given back in two steps, with `between` queued after the
/// first so that they do not become one: what the page is shown with.
fn given_back(between: impl Fn(&Session) -> Command) -> (Session, Session) {
    let start = lined();
    let mut session = Session::open(start.save());
    let restyle = |session: &mut Session, from, to| {
        let item = run(session, "Hello");
        let look = Command::RestyleTextRun { item, from, to };
        session.record_in_the_queue(look).expect("restyles");
    };
    restyle(&mut session, BOTH, PLAIN);
    assert_eq!(count(&session), 3);
    let edit = between(&session);
    session.record_in_the_queue(edit).expect("edits");
    restyle(&mut session, PLAIN, BOTH);
    assert_eq!(count(&Session::open(session.save())), 5);
    (start, session)
}

#[test]
fn a_line_given_back_to_the_same_word_is_shown_again() {
    let (start, session) = given_back(|session| moved(session, "world"));
    assert_eq!(lines_of(&session, "Hello"), lines_of(&start, "Hello"));
}

/// The save draws it for the word as it is by then.
#[test]
fn a_line_given_back_to_a_changed_word_is_a_new_one() {
    let (_, session) = given_back(|session| moved(session, "Hello"));
    assert_eq!(count(&session), 3);
}

/// A selection of the word and its lines moves each of them once.
#[test]
fn a_word_moved_together_with_its_lines_keeps_them() {
    let mut session = lined();
    let selection = Selection {
        runs: vec![run(&session, "Hello")],
        paths: lines_of(&session, "Hello"),
        ..Selection::default()
    };
    session.record(pdf_edit::move_selection(&selection, 30.0, -100.0).unwrap());
    lines_of(&session, "Hello");
    session.record(removed(&session, "Hello"));
    assert_eq!(count(&session), 3);
}

/// Dragged away from its word, a line is a shape like any other.
#[test]
fn a_line_moved_away_stays_when_the_word_goes() {
    let mut session = lined();
    let item = lines_of(&session, "Hello").remove(0);
    let to = Rect {
        y: item.bbox.y + 60.0,
        ..item.bbox
    };
    session.record(Command::MovePath { item, to });
    session.record(moved(&session, "Hello"));
    session.record(removed(&session, "Hello"));
    assert_eq!(count(&session), 4);
}

#[test]
fn the_lines_of_a_word_made_larger_go_with_it() {
    let mut session = lined();
    session.record(Command::SetTextStyle {
        texts: vec![StyledText::single(run(&session, "Hello"))],
        family: None,
        size: Some(30.0),
        fill: None,
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    });
    session.record(moved(&session, "Hello"));
    assert_eq!(count(&session), 5);
    session.record(removed(&session, "Hello"));
    assert_eq!(count(&session), 3);
}

#[test]
fn the_lines_of_a_retyped_word_go_with_it() {
    let mut session = lined();
    let item = run(&session, "Hello");
    let after = "Hello there".to_string();
    session.record(Command::ReplaceTextRunContent { item, after });
    session.record(moved(&session, "Hello there"));
    assert_eq!(count(&session), 5);
    session.record(removed(&session, "Hello there"));
    assert_eq!(count(&session), 3);
}

fn restyled(session: &Session, from: TextRunLook, to: TextRunLook) -> Command {
    let words = ["Hello", "world"].map(|word| Command::RestyleTextRun {
        item: run(session, word),
        from,
        to,
    });
    Command::Batch(words.to_vec())
}

/// The second look of both words is folded into the first, which is written
/// before the line of one of them is moved.
#[test]
fn the_lines_of_several_words_come_off_after_one_was_moved() {
    let mut session = lined();
    let bold = TextRunLook { bold: true, ..BOTH };
    session.record(restyled(&session, BOTH, bold));
    let item = lines_of(&session, "Hello").remove(0);
    let to = Rect {
        y: item.bbox.y + 60.0,
        ..item.bbox
    };
    session.record(Command::MovePath { item, to });
    session.record(restyled(&session, bold, PLAIN));
    assert_eq!(count(&session), 2, "the box, and the line moved away");
}

/// A line edited before the step that a new edit is folded into is where it
/// was then, so a file that cannot be written halfway takes the edit.
#[test]
fn a_line_edited_first_does_not_ask_for_a_save() {
    let mut session = lined();
    for line in lines_of(&session, "Hello") {
        session
            .record_in_the_queue(Command::RemovePath(line))
            .expect("deletes");
    }
    let both = |session: &Session| {
        let words = ["Hello", "world"].map(|word| moved(session, word));
        Command::Batch(words.to_vec())
    };
    for _ in 0..2 {
        let block = both(&session);
        session.record_in_the_queue(block).expect("moves");
        session.assert_saved_as_shown();
    }
    assert_eq!(count(&session), 3);
}

/// What can be done to the word and its underline.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    MoveWord,
    MoveLine,
    PutLineBack,
    ResizeLine,
    MoveBoth,
    RemoveWord,
    RemoveLine,
    TakeOff,
    Retype,
    Larger,
    Bold,
}

const STEPS: [Step; 11] = [
    Step::MoveWord,
    Step::MoveLine,
    Step::PutLineBack,
    Step::ResizeLine,
    Step::MoveBoth,
    Step::RemoveWord,
    Step::RemoveLine,
    Step::TakeOff,
    Step::Retype,
    Step::Larger,
    Step::Bold,
];

/// `step` on what the page shows; `None` once there is nothing to do it to.
fn command(session: &Session, step: Step) -> Option<Command> {
    let page = session.read();
    let word = page
        .text_runs
        .iter()
        .find(|run| run.text.starts_with("Hello"));
    // The only thin shape that is not under the other word.
    let other = run(session, "world").bbox.y;
    let line = (page.paths.iter())
        .find(|path| path.bbox.height < 12.0 && (path.bbox.y - other).abs() > 5.0);
    let runs: Vec<TextRun> = word.cloned().into_iter().collect();
    let paths: Vec<PathItem> = line.cloned().into_iter().collect();
    let all = Selection {
        runs: runs.clone(),
        paths: paths.clone(),
        ..Selection::default()
    };
    match step {
        Step::MoveWord => word.map(|_| Command::MoveTextRun {
            item: runs[0].clone(),
            to: Rect {
                x: runs[0].bbox.x + 40.0,
                y: runs[0].bbox.y - 100.0,
                ..runs[0].bbox
            },
        }),
        Step::MoveLine => line.map(|line| Command::MovePath {
            item: line.clone(),
            to: Rect {
                x: line.bbox.x + 15.0,
                y: line.bbox.y + 50.0,
                ..line.bbox
            },
        }),
        // To where the other word has its own, for a word of this size.
        Step::PutLineBack => line.zip(word).map(|(line, word)| {
            let other = run(session, "world").bbox;
            let mut lines = page.paths.iter().map(|path| path.bbox);
            let under = lines.find(|line| line.height < 12.0 && (line.y - other.y).abs() < 5.0);
            let down = under.expect("its line").y - other.y;
            Command::MovePath {
                item: line.clone(),
                to: Rect {
                    x: word.bbox.x,
                    y: word.bbox.y + down * word.bbox.height / other.height,
                    ..line.bbox
                },
            }
        }),
        Step::ResizeLine => line.map(|line| Command::ResizePath {
            item: line.clone(),
            to: Rect {
                width: line.bbox.width + 9.0,
                height: line.bbox.height + 3.0,
                ..line.bbox
            },
        }),
        Step::MoveBoth => pdf_edit::move_selection(&all, 30.0, -70.0),
        Step::RemoveWord => runs.first().cloned().map(Command::RemoveTextRun),
        Step::RemoveLine => paths.first().cloned().map(Command::RemovePath),
        Step::TakeOff | Step::Bold => {
            let item = runs.first()?.clone();
            let from = look(session, &item);
            let mut to = from;
            if step == Step::Bold {
                to.bold = true;
            } else {
                to.underline = false;
            }
            (to != from).then_some(Command::RestyleTextRun { item, from, to })
        }
        Step::Retype => word.map(|word| Command::ReplaceTextRunContent {
            item: word.clone(),
            after: format!("{} you", word.text),
        }),
        Step::Larger => word.map(|word| Command::SetTextStyle {
            texts: vec![StyledText::single(word.clone())],
            family: None,
            size: Some(word.bbox.height * 1.5),
            fill: None,
            letter_spacing: None,
            arrange: None,
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        }),
    }
}

/// What the underline button shows for the word; `None` once it is gone.
fn underlined(session: &Session) -> Option<bool> {
    let runs = session.read().text_runs;
    let word = runs.iter().find(|run| run.text.starts_with("Hello"))?;
    Some(look(session, word).underline)
}

fn look(session: &Session, run: &TextRun) -> TextRunLook {
    let sources = pdf_save::ImportedSources::none();
    let (document, base) = (&session.document, &session.base);
    let look = pdf_save::pending_text_run_look_of(document, base, sources, run);
    look.unwrap().expect("a look").look
}

fn underline(session: &Session, on: bool) -> Command {
    let item = run(session, "Hello");
    let from = look(session, &item);
    let to = TextRunLook {
        underline: on,
        ..from
    };
    Command::RestyleTextRun { item, from, to }
}

fn bold(session: &Session) -> Command {
    let item = run(session, "Hello");
    let from = look(session, &item);
    let to = TextRunLook { bold: true, ..from };
    Command::RestyleTextRun { item, from, to }
}

/// The underline of the first word: the lower of its two lines.
fn underline_of(session: &Session) -> PathItem {
    let mut lines = lines_of(session, "Hello");
    lines.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    lines.remove(0)
}

fn saved_look(session: &Session) -> TextRunLook {
    let saved = Session::open(session.save());
    look(&saved, &run(&saved, "Hello"))
}

/// Only the line that was deleted is off, and only of its word.
#[test]
fn a_look_keeps_the_line_that_was_not_deleted() {
    let mut session = lined();
    session.record(Command::RemovePath(underline_of(&session)));
    let strike = TextRunLook {
        strike: true,
        ..PLAIN
    };
    assert_eq!(look(&session, &run(&session, "Hello")), strike);
    assert_eq!(look(&session, &run(&session, "world")), BOTH);
    session.undo();
    assert_eq!(look(&session, &run(&session, "Hello")), BOTH);
}

/// The underline goes on again whichever way it came off, and stays on when
/// the old line, by then a shape like any other, is edited again.
#[test]
fn an_underline_put_on_again_is_drawn_and_shown_as_on() {
    let raised = |line: PathItem| Command::MovePath {
        to: Rect {
            y: line.bbox.y + 60.0,
            ..line.bbox
        },
        item: line,
    };
    let edits: [&dyn Fn(PathItem) -> Command; 2] = [&Command::RemovePath, &raised];
    for bold_first in [false, true] {
        for edit in edits {
            let mut session = lined();
            if bold_first {
                session.record(bold(&session));
            }
            let line = underline_of(&session);
            session.record(edit(line.clone()));
            assert!(!look(&session, &run(&session, "Hello")).underline);

            session.try_record(underline(&session, true)).unwrap();

            let on = |session: &Session| look(session, &run(session, "Hello")).underline;
            assert!(on(&session) && saved_look(&session).underline);
            let old = session.read().paths;
            if let Some(old) = old
                .into_iter()
                .find(|path| path.bbox.y > line.bbox.y + 50.0)
            {
                session.try_record(raised(old)).unwrap();
                assert!(on(&session) && saved_look(&session).underline);
            }
            session.try_record(underline(&session, false)).unwrap();
            assert!(!on(&session) && !saved_look(&session).underline);
        }
    }
}

/// The same for several words given a look at once.
#[test]
fn a_look_of_several_words_does_not_bring_a_deleted_line_back() {
    let mut session = lined();
    let bolder = TextRunLook { bold: true, ..BOTH };
    session.record(restyled(&session, BOTH, bolder));
    session.record(Command::RemovePath(underline_of(&session)));
    let words = ["Hello", "world"].map(|word| {
        let item = run(&session, word);
        let from = look(&session, &item);
        let to = TextRunLook {
            italic: true,
            ..from
        };
        Command::RestyleTextRun { item, from, to }
    });
    session.record(Command::Batch(words.to_vec()));
    assert_eq!(count(&session), 4);
    let now = saved_look(&session);
    assert!(now.bold && now.italic && now.strike && !now.underline);
}

/// Moves the word and its lines together, twice, with a look between: no save
/// is asked for, as each line stays under its word.
#[test]
fn a_bold_word_moved_again_with_its_lines_does_not_ask_for_a_save() {
    let mut session = lined();
    let both = |session: &Session| {
        let selection = Selection {
            runs: vec![run(session, "Hello")],
            paths: lines_of(session, "Hello"),
            ..Selection::default()
        };
        pdf_edit::move_selection(&selection, 30.0, -100.0).unwrap()
    };
    for bolder in [true, false] {
        let block = both(&session);
        session.record_in_the_queue(block).expect("moves");
        if bolder {
            let look = bold(&session);
            session.record_in_the_queue(look).expect("restyles");
        }
        session.assert_saved_as_shown();
    }
    assert_eq!(lines_of(&session, "Hello").len(), 2);
    assert_eq!(count(&session), 5);
}

/// Every order of taking the underline away and putting it back with looks
/// between keeps it, whether the queue was written on the way or not.
#[test]
fn an_underline_put_back_in_its_place_is_the_words_again() {
    for written in [false, true] {
        let mut session = lined();
        let line = underline_of(&session);
        let there = line.bbox;
        let away = Rect {
            y: there.y + 60.0,
            ..there
        };
        session.record(Command::MovePath {
            item: line.clone(),
            to: away,
        });
        if written {
            session = Session::open(session.save());
        }
        session.record(bold(&session));
        let item = (session.read().paths.into_iter())
            .find(|path| (path.bbox.y - away.y).abs() < 0.1)
            .expect("the line");
        session.record(Command::MovePath { item, to: there });
        assert!(look(&session, &run(&session, "Hello")).underline);
        let item = run(&session, "Hello");
        let from = look(&session, &item);
        let to = TextRunLook {
            italic: true,
            ..from
        };
        session.record(Command::RestyleTextRun { item, from, to });
        assert_eq!(count(&session), 5);
        assert_eq!(saved_look(&session), to);
    }
}

/// Every three edits in a row leave the shapes they leave when the file is
/// saved after each, shown and saved.
#[test]
fn no_order_of_edits_leaves_a_line_behind() {
    let mut start = Session::open(one_page(
        b"300 300 50 20 re f BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -40 Td (world) Tj ET",
    ));
    for word in ["Hello", "world"] {
        let item = run(&start, word);
        let to = TextRunLook {
            underline: true,
            ..PLAIN
        };
        let from = PLAIN;
        start
            .try_record(Command::RestyleTextRun { item, from, to })
            .unwrap();
    }
    let file = start.save();
    let boxes = |session: &Session| {
        let mut boxes: Vec<[i64; 4]> = (session.read().paths.iter())
            .map(|path| path.bbox)
            .map(|b| [b.x, b.y, b.width, b.height].map(|side| (side * 100.0).round() as i64))
            .collect();
        boxes.sort_unstable();
        boxes
    };
    let after = |first: Step| {
        let mut wrong = Vec::new();
        for second in STEPS {
            for third in STEPS {
                let steps = [first, second, third];
                let mut queued = Session::open(file.clone());
                let mut saved = Session::open(file.clone());
                for (at, step) in steps.into_iter().enumerate() {
                    let (Some(now), Some(then)) = (command(&queued, step), command(&saved, step))
                    else {
                        break;
                    };
                    if let Err(refusal) = queued.try_record(now) {
                        wrong.push(format!("{:?}: {refusal}", &steps[..=at]));
                        break;
                    }
                    saved.try_record(then).unwrap();
                    saved = Session::open(saved.save());
                    let expected = boxes(&saved);
                    let shown = boxes(&queued) == expected;
                    let save = || Session::open(queued.save());
                    let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(save));
                    let written = written.map(|written| boxes(&written) == expected);
                    let written = written.map_err(|_| "does not save");
                    let look = underlined(&queued) == underlined(&saved);
                    if !shown || !look || written != Ok(true) {
                        wrong.push(format!(
                            "{:?}: shown {shown}, look {look}, written {written:?}",
                            &steps[..=at]
                        ));
                        break;
                    }
                }
            }
        }
        wrong
    };
    let mut wrong: Vec<String> = std::thread::scope(|scope| {
        let after = &after;
        let all = STEPS.map(|first| scope.spawn(move || after(first)));
        all.into_iter()
            .flat_map(|one| one.join().unwrap())
            .collect()
    });
    wrong.dedup();
    assert!(
        wrong.is_empty(),
        "{} of them:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// What can be done to two words, only the first of them underlined in the
/// file, and to that line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pair {
    MoveHello,
    MoveWorld,
    /// The other word together with the line, wherever that is.
    MoveWorldAndLine,
    LineUnderHello,
    LineUnderWorld,
    LineAway,
    BoldHello,
    BoldWorld,
    /// The underline on, or off when it is on.
    ToggleHello,
    ToggleWorld,
}

const PAIR: [Pair; 10] = [
    Pair::MoveHello,
    Pair::MoveWorld,
    Pair::MoveWorldAndLine,
    Pair::LineUnderHello,
    Pair::LineUnderWorld,
    Pair::LineAway,
    Pair::BoldHello,
    Pair::BoldWorld,
    Pair::ToggleHello,
    Pair::ToggleWorld,
];

fn hello_underlined() -> Vec<u8> {
    let mut session = Session::open(one_page(
        b"BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -40 Td (world) Tj ET",
    ));
    session
        .try_record(underlined_as(&session, "Hello", true))
        .unwrap();
    session.save()
}

fn underlined_as(session: &Session, word: &str, underline: bool) -> Command {
    let item = run(session, word);
    let from = look(session, &item);
    let to = TextRunLook { underline, ..from };
    Command::RestyleTextRun { item, from, to }
}

/// `step` on what `session` shows, `line` being the box of the line it takes;
/// `None` when there is none, or it would change nothing.
fn pair_command(session: &Session, step: Pair, line: Option<Rect>) -> Option<Command> {
    let shift = |word: &str, x: f64, y: f64| {
        let item = run(session, word);
        let to = Rect {
            x: item.bbox.x + x,
            y: item.bbox.y + y,
            ..item.bbox
        };
        Command::MoveTextRun { item, to }
    };
    let line = || {
        let line = line?;
        let mut paths = session.read().paths.into_iter();
        paths.find(|path| pair_box(path.bbox) == pair_box(line))
    };
    let put = |x: f64, y: f64| {
        let item = line()?;
        let to = Rect { x, y, ..item.bbox };
        (pair_box(to) != pair_box(item.bbox)).then_some(Command::MovePath { item, to })
    };
    // Where the save draws it for a text of this size.
    let under = |word: &str| {
        let bbox = run(session, word).bbox;
        put(bbox.x, bbox.y + LINE_DOWN)
    };
    let bolder = |word: &str| {
        let item = run(session, word);
        let from = look(session, &item);
        let to = TextRunLook { bold: true, ..from };
        (from != to).then_some(Command::RestyleTextRun { item, from, to })
    };
    let toggled = |word: &str| {
        let on = look(session, &run(session, word)).underline;
        Some(underlined_as(session, word, !on))
    };
    match step {
        Pair::MoveHello => Some(shift("Hello", 40.0, -100.0)),
        Pair::MoveWorld => Some(shift("world", 30.0, -70.0)),
        Pair::MoveWorldAndLine => {
            let all = Selection {
                runs: vec![run(session, "world")],
                paths: vec![line()?],
                ..Selection::default()
            };
            pdf_edit::move_selection(&all, 25.0, -60.0)
        }
        Pair::LineUnderHello => under("Hello"),
        Pair::LineUnderWorld => under("world"),
        Pair::LineAway => put(400.0, 600.0),
        Pair::BoldHello => bolder("Hello"),
        Pair::BoldWorld => bolder("world"),
        Pair::ToggleHello => toggled("Hello"),
        Pair::ToggleWorld => toggled("world"),
    }
}

/// From the box of a word of this size to that of its underline.
const LINE_DOWN: f64 = 1.2;

fn pair_box(b: Rect) -> [i64; 4] {
    [b.x, b.y, b.width, b.height].map(|side| (side * 100.0).round() as i64)
}

fn pair_boxes(session: &Session) -> Vec<[i64; 4]> {
    let paths = session.read().paths;
    let mut boxes: Vec<_> = paths.iter().map(|path| pair_box(path.bbox)).collect();
    boxes.sort_unstable();
    boxes
}

fn pair_looks(session: &Session) -> [TextRunLook; 2] {
    ["Hello", "world"].map(|word| look(session, &run(session, word)))
}

/// Does `steps` one after another without saving, and again saving after each,
/// and says where the two part: in the shapes shown or saved, or in the looks.
/// Otherwise how many of them there was something to do for: it stops at the
/// first there was not.
fn pair_parts(file: &[u8], steps: &[Pair]) -> Result<usize, String> {
    let mut queued = Session::open(file.to_vec());
    let mut saved = Session::open(file.to_vec());
    for (at, step) in steps.iter().enumerate() {
        let line = queued.read().paths.first().map(|path| path.bbox);
        let now = pair_command(&queued, *step, line);
        let then = pair_command(&saved, *step, line);
        let (Some(now), Some(then)) = (now, then) else {
            return Ok(at);
        };
        let done = &steps[..=at];
        queued
            .try_record(now)
            .map_err(|refusal| format!("{done:?}: {refusal}"))?;
        saved.try_record(then).unwrap();
        saved = Session::open(saved.save());
        let (expected, looks) = (pair_boxes(&saved), pair_looks(&saved));
        let mut missing = expected.clone();
        // A line the queue draws anew is listed once it is written.
        let shown = pair_boxes(&queued).iter().all(|shown| {
            let at = missing.iter().position(|bbox| bbox == shown);
            at.map(|at| missing.remove(at)).is_some()
        });
        let shown = shown && missing.len() <= looks.iter().filter(|look| look.underline).count();
        let look = pair_looks(&queued) == looks;
        let save = || Session::open(queued.save());
        let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(save));
        let written = written.map_err(|_| "does not save");
        let written = written.map(|written| {
            (
                pair_boxes(&written) == expected,
                pair_looks(&written) == looks,
            )
        });
        if !shown || !look || written != Ok((true, true)) {
            return Err(format!(
                "{done:?}: shown {shown}, look {look}, written {written:?}"
            ));
        }
    }
    Ok(steps.len())
}

/// The line goes with the other word, and not with the one it was drawn for.
#[test]
fn a_line_taken_along_by_another_word_leaves_its_own_alone() {
    let steps = [Pair::MoveHello, Pair::LineUnderWorld, Pair::MoveHello];
    assert_eq!(pair_parts(&hello_underlined(), &steps), Ok(3));
    let steps = [Pair::MoveHello, Pair::MoveWorldAndLine, Pair::MoveHello];
    assert_eq!(pair_parts(&hello_underlined(), &steps), Ok(3));
}

#[test]
fn a_line_dragged_from_under_a_bold_word_is_not_drawn_again() {
    let steps = [Pair::LineUnderWorld, Pair::BoldWorld, Pair::LineAway];
    assert_eq!(pair_parts(&hello_underlined(), &steps), Ok(3));
}

#[test]
fn an_underline_taken_off_takes_the_line_put_there_too() {
    let steps = [Pair::ToggleWorld, Pair::LineUnderWorld, Pair::ToggleWorld];
    assert_eq!(pair_parts(&hello_underlined(), &steps), Ok(3));
}

#[test]
fn a_line_put_under_a_moved_word_goes_where_that_goes_next() {
    let steps = [Pair::MoveWorld, Pair::LineUnderWorld, Pair::MoveWorld];
    assert_eq!(pair_parts(&hello_underlined(), &steps), Ok(3));
}

/// [`no_order_of_edits_leaves_a_line_behind`] with a line that goes from one
/// word to another.
#[test]
fn no_order_of_edits_of_two_words_mistakes_whose_a_line_is() {
    let file = hello_underlined();
    let (line, word) = {
        let session = Session::open(file.clone());
        (session.read().paths[0].bbox, run(&session, "Hello").bbox)
    };
    assert!(
        (line.y - word.y - LINE_DOWN).abs() < 0.1,
        "{line:?} {word:?}"
    );
    let after = |first: Pair| -> Vec<String> {
        let orders = PAIR
            .iter()
            .flat_map(|second| PAIR.map(|third| (*second, third)));
        orders
            .filter_map(|(second, third)| pair_parts(&file, &[first, second, third]).err())
            .collect()
    };
    let mut wrong: Vec<String> = std::thread::scope(|scope| {
        let after = &after;
        let all = PAIR.map(|first| scope.spawn(move || after(first)));
        all.into_iter()
            .flat_map(|one| one.join().unwrap())
            .collect()
    });
    wrong.dedup();
    let count = wrong.len();
    assert!(wrong.is_empty(), "{count} of them:\n{}", wrong.join("\n"));
}

/// Under no word before or after, the line has nothing to do with the words
/// moved again, so a file that cannot be written halfway takes the edit.
#[test]
fn a_line_under_no_word_does_not_ask_for_a_save() {
    let mut session = Session::open(hello_underlined());
    let line = Some(session.read().paths[0].bbox);
    session.record(pair_command(&session, Pair::LineAway, line).unwrap());
    let mut session = Session::open(session.save());
    let both = |session: &Session| {
        let words = ["Hello", "world"].map(|word| moved(session, word));
        Command::Batch(words.to_vec())
    };
    let block = both(&session);
    session.record_in_the_queue(block).expect("moves");
    let item = session.read().paths[0].clone();
    let to = Rect {
        y: item.bbox.y + 50.0,
        ..item.bbox
    };
    let line = Command::MovePath { item, to };
    session.record_in_the_queue(line).expect("moves the line");
    let block = both(&session);
    session.record_in_the_queue(block).expect("moves again");
    session.assert_saved_as_shown();
}

/// Moved with its lines, a word has them where it did, so its next look goes
/// with the one before in a file that cannot be written halfway.
#[test]
fn a_look_given_again_after_a_move_with_the_lines_does_not_ask_for_a_save() {
    let mut session = lined();
    let look = bold(&session);
    session.record_in_the_queue(look).expect("restyles");
    let selection = Selection {
        runs: vec![run(&session, "Hello")],
        paths: lines_of(&session, "Hello"),
        ..Selection::default()
    };
    let block = pdf_edit::move_selection(&selection, 30.0, -100.0).unwrap();
    session.record_in_the_queue(block).expect("moves");
    let item = run(&session, "Hello");
    let from = self::look(&session, &item);
    let to = TextRunLook {
        italic: true,
        ..from
    };
    let again = Command::RestyleTextRun { item, from, to };
    session.record_in_the_queue(again).expect("restyles again");
    session.assert_saved_as_shown();
    assert_eq!(saved_look(&session), to);
}

/// Moves the only shape that is no line, which has nothing to do with any.
fn box_moved(session: &Session) -> Command {
    let mut paths = session.read().paths.into_iter();
    let item = paths.find(|path| path.bbox.height > 15.0).expect("the box");
    let to = Rect {
        x: item.bbox.x + 20.0,
        ..item.bbox
    };
    Command::MovePath { item, to }
}

/// Left shorter than the word by a retype, the line comes back as it was: a
/// file that cannot be written halfway takes that, whatever else was moved.
#[test]
fn a_short_line_taken_off_and_given_back_does_not_ask_for_a_save() {
    let mut session = lined();
    let (item, after) = (run(&session, "Hello"), "Hello there".to_string());
    session.record(Command::ReplaceTextRunContent { item, after });
    let mut session = Session::open(session.save());
    let other = box_moved(&session);
    session.record_in_the_queue(other).expect("moves the box");
    for underline in [false, true] {
        let toggle = underlined_as(&session, "Hello there", underline);
        session.record_in_the_queue(toggle).expect("toggles");
        session.assert_saved_as_shown();
    }
    assert_eq!(count(&session), 5);
}

/// Its line is only in the queue, and goes from there with the word.
#[test]
fn a_word_just_underlined_is_deleted_without_a_save() {
    let mut session = Session::open(one_page(
        b"300 300 50 20 re f BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -40 Td (world) Tj ET \
          /VUnderline BMC q 1 0 0 1 0 0 cm 1 0 0 1 300 500 cm 0 0 0 rg 0 0 30 0.6 re f Q EMC",
    ));
    let under = TextRunLook {
        underline: true,
        ..PLAIN
    };
    let both = restyled(&session, PLAIN, under);
    session.record_in_the_queue(both).expect("underlines");
    let other = box_moved(&session);
    session.record_in_the_queue(other).expect("moves the box");
    let word = removed(&session, "Hello");
    session.record_in_the_queue(word).expect("deletes");
    assert_eq!(count(&Session::open(session.save())), 3);
}

/// Both words on one line of text, in a font with a bold face that is wider.
fn hello_struck_world_underlined() -> Session {
    let mut session = Session::open(page_in(
        b"BT /F1 12 Tf 72 700 Td (Hello) Tj ( ) Tj (world) Tj ET",
        &["Helvetica", "Helvetica-Bold"],
    ));
    for (word, to) in [
        ("Hello", BOTH),
        (
            "world",
            TextRunLook {
                underline: true,
                ..PLAIN
            },
        ),
    ] {
        let (item, from) = (run(&session, word), PLAIN);
        let lines = Command::RestyleTextRun { item, from, to };
        session.try_record(lines).expect("draws the lines");
    }
    Session::open(session.save())
}

/// Bold, the first word is wider and pushes the second along, off its line. The
/// queue is written on the way, so its line is not under it when it is given
/// its next look, which asks for no line: none is drawn.
#[test]
fn a_word_pushed_off_its_line_is_not_given_another() {
    let mut session = hello_struck_world_underlined();
    let start = pair_boxes(&session);
    assert_eq!(start.len(), 3);
    let both = |session: &Session, bold: bool| {
        let words = ["Hello", "world"].map(|word| {
            let item = run(session, word);
            let from = look(session, &item);
            let to = TextRunLook { bold, ..from };
            Command::RestyleTextRun { item, from, to }
        });
        Command::Batch(words.to_vec())
    };
    session.record(both(&session, true));
    let line = underline_of(&session);
    let off = pair_box(line.bbox);
    session.record(Command::RemovePath(line));
    session.record(both(&session, false));
    let left: Vec<_> = start.into_iter().filter(|line| *line != off).collect();
    assert_eq!(pair_boxes(&session), left);
    assert_eq!(pair_boxes(&Session::open(session.save())), left);
}

/// Turned off and on again in one step of the queue, the underline is asked
/// for: it is drawn where a bolder word before has pushed this one.
#[test]
fn an_underline_put_on_again_under_a_pushed_word_is_drawn() {
    let mut session = hello_struck_world_underlined();
    let bolder = bold(&session);
    session.record_in_the_queue(bolder).expect("restyles");
    for underline in [false, true] {
        let toggle = underlined_as(&session, "world", underline);
        session.try_record(toggle).expect("toggles");
        let saved = Session::open(session.save());
        assert_eq!(look(&saved, &run(&saved, "world")).underline, underline);
    }
}

/// Several lines of text in a font that has no "ñ".
fn quote() -> Session {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
    Session::open(std::fs::read(path).expect("committed fixture must be readable"))
}

/// A letter the font lacks leaves a line in several runs, of which only the
/// first are over the underline it had. Put on again, it is under them all.
#[test]
fn an_underline_put_on_again_goes_under_all_of_a_split_line() {
    let mut session = quote();
    let line = |session: &Session| -> Vec<TextRun> {
        let runs = session.read().text_runs;
        let start = runs.iter().find(|run| run.text.starts_with("APERTURA"));
        let y = start.expect("the line").bbox.y;
        runs.into_iter()
            .filter(|run| (run.bbox.y - y).abs() < 1.0)
            .collect()
    };
    let toggled = |session: &Session, underline: bool| {
        let restyles = line(session).into_iter().map(|item| {
            let from = look(session, &item);
            let to = TextRunLook { underline, ..from };
            Command::RestyleTextRun { item, from, to }
        });
        Command::Batch(restyles.collect())
    };
    session
        .try_record(toggled(&session, true))
        .expect("underlines");
    let mut session = Session::open(session.save());
    let item = line(&session).remove(0);
    let after = "APERTURA: Dos hojas pequeñas".to_string();
    session
        .try_record(Command::ReplaceTextRunContent { item, after })
        .expect("retypes");
    for underline in [false, true] {
        session
            .try_record(toggled(&session, underline))
            .expect("toggles");
        let saved = Session::open(session.save());
        let runs = line(&saved);
        assert!(runs.len() > 1);
        for run in runs {
            assert_eq!(look(&saved, &run).underline, underline, "{run:?}");
        }
    }
}

/// A letter the font lacks leaves two lines in several runs each, so what the
/// second is called on the page written is by then a run of the first. Another
/// look given to it keeps its underline.
#[test]
fn a_split_line_keeps_its_underline_after_another_line_is_split() {
    let mut session = quote();
    let line = |session: &Session, start: &str| -> Vec<TextRun> {
        let runs = session.read().text_runs;
        let first = runs.iter().find(|run| run.text.starts_with(start));
        let y = first.expect("the line").bbox.y;
        (runs.into_iter())
            .filter(|run| (run.bbox.y - y).abs() < 1.0)
            .collect()
    };
    let item = line(&session, "APERTURA").remove(0);
    let from = look(&session, &item);
    let to = TextRunLook {
        underline: true,
        ..from
    };
    let underline = Command::RestyleTextRun { item, from, to };
    session.try_record(underline).expect("underlines");
    let mut session = Session::open(session.save());
    for (start, after) in [
        ("COMPOSICI", "COMPOSICIÓN: caño"),
        ("APERTURA", "APERTURA: Dos hojas pequeñas"),
    ] {
        let (item, after) = (line(&session, start).remove(0), after.to_string());
        let retype = Command::ReplaceTextRunContent { item, after };
        session.try_record(retype).expect("retypes");
    }
    let item = line(&session, "APERTURA").remove(0);
    let from = look(&session, &item);
    let to = TextRunLook {
        strike: true,
        ..from
    };
    assert!(from.underline);
    let strike = Command::RestyleTextRun { item, from, to };
    session.try_record(strike).expect("strikes");
    let saved = Session::open(session.save());
    for run in line(&saved, "APERTURA") {
        assert_eq!(look(&saved, &run), to, "{run:?}");
    }
}

/// The same for a word that is in several runs by then, for a letter its font
/// lacks: where the first of them starts tells whether it is over its line.
#[test]
fn a_split_word_pushed_off_its_line_is_not_given_another() {
    let page = page_in(
        b"BT /F1 10 Tf 72 700 Td (Hell) Tj ( ) Tj (world) Tj ET",
        &["Helvetica", "Helvetica-Bold"],
    );
    let mut page = lopdf::Document::load_mem(&page).unwrap();
    // A subset, with no encoding that has an "ñ".
    let id = page.page_iter().next().unwrap();
    let resources = page.get_dictionary_mut(id).unwrap();
    let fonts = resources
        .get_mut(b"Resources")
        .unwrap()
        .as_dict_mut()
        .unwrap();
    let fonts = fonts.get_mut(b"Font").unwrap().as_dict_mut().unwrap();
    let font = fonts.get_mut(b"F1").unwrap().as_dict_mut().unwrap();
    font.set("BaseFont", "ABCDEF+Helvetica");
    font.remove(b"Encoding");
    let mut bytes = Vec::new();
    page.save_to(&mut bytes).unwrap();
    let mut session = Session::open(bytes);
    let underline = underlined_as(&session, "world", true);
    session.try_record(underline).expect("underlines");
    let mut session = Session::open(session.save());
    let (item, after) = (run(&session, "world"), "wo\u{f1}ld".to_string());
    let retype = Command::ReplaceTextRunContent { item, after };
    session.try_record(retype).expect("retypes");
    for (word, bold, strike) in [("Hell", true, false), ("wo\u{f1}ld", false, true)] {
        let item = run(&session, word);
        let from = look(&session, &item);
        let to = TextRunLook {
            bold,
            strike,
            ..from
        };
        let look = Command::RestyleTextRun { item, from, to };
        session.try_record(look).expect("restyles");
    }
    // Its underline, and a strike for each of its three runs.
    assert_eq!(count(&Session::open(session.save())), 4);
}

/// A text format that takes the bold off the first word brings the second back
/// over the underline it was pushed off. Struck by then, it has its lines
/// written again after that, and the underline is kept.
#[test]
fn a_word_a_format_brings_back_over_its_line_keeps_it() {
    let mut session = hello_struck_world_underlined();
    let bolder = bold(&session);
    session.record(bolder);
    let item = run(&session, "world");
    let from = look(&session, &item);
    let to = TextRunLook {
        strike: true,
        ..from
    };
    let strike = Command::RestyleTextRun { item, from, to };
    session.try_record(strike).expect("strikes");
    let words = ["Hello", "world"].map(|word| run(&session, word));
    let mut format: Vec<_> = (words.iter())
        .map(|item| {
            let (item, from) = (item.clone(), look(&session, item));
            let to = TextRunLook {
                bold: false,
                ..from
            };
            Command::RestyleTextRun { item, from, to }
        })
        .collect();
    format.push(Command::SetTextStyle {
        texts: pdf_edit::styled_texts(&session.read().text_runs, &words),
        family: None,
        size: None,
        fill: None,
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        lines: Vec::new(),
        word_spacings: Vec::new(),
    });
    session.try_format(Command::Batch(format)).expect("formats");
    let saved = Session::open(session.save());
    for word in ["Hello", "world"] {
        assert_eq!(look(&saved, &run(&saved, word)), BOTH);
        assert_eq!(look(&session, &run(&session, word)), BOTH);
    }
    assert_eq!(count(&saved), 4);
}

/// [`lined`] with everything in one stream, as another program may write it.
fn lined_in_one_stream(lines_first: bool) -> Session {
    let mut doc = lopdf::Document::load_mem(&lined().save()).unwrap();
    let page = doc.get_pages()[&1];
    let mut streams: Vec<Vec<u8>> = (doc.get_page_contents(page).iter())
        .map(|id| doc.get_object(*id).unwrap().as_stream().unwrap())
        .map(|stream| {
            let plain = stream.decompressed_content();
            plain.unwrap_or_else(|_| stream.content.clone())
        })
        .collect();
    assert!(streams.len() > 1);
    if lines_first {
        streams.rotate_left(1);
    }
    let content = doc.add_object(Stream::new(dictionary! {}, streams.join(&b'\n')));
    let page = doc.get_dictionary_mut(page).unwrap();
    page.set("Contents", content);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let session = Session::open(bytes);
    assert_eq!(count(&session), 5);
    session
}

/// `session` saved after `edit`, which has to undo.
fn edited(session: &mut Session, edit: Command) -> Session {
    let before = session.read();
    session.record(edit);
    let saved = Session::open(session.save());
    session.undo();
    assert_eq!(session.read(), before);
    session.redo();
    saved
}

#[test]
fn lines_in_the_stream_of_their_words_go_with_them() {
    for lines_first in [false, true] {
        for words in [&["Hello"][..], &["world"], &["Hello", "world"]] {
            let edit = |of: fn(&Session, &str) -> Command, session: &Session| match words {
                [word] => of(session, word),
                _ => Command::Batch(words.iter().map(|word| of(session, word)).collect()),
            };
            let mut session = lined_in_one_stream(lines_first);
            let moves = edit(moved, &session);
            let saved = edited(&mut session, moves);
            assert_eq!(count(&saved), 5);
            for word in ["Hello", "world"] {
                lines_of(&saved, word);
            }
            let after_the_move = edit(removed, &session);
            session.record(after_the_move);
            let mut unmoved = lined_in_one_stream(lines_first);
            let removes = edit(removed, &unmoved);
            for saved in [session, edited(&mut unmoved, removes)] {
                assert_eq!(count(&saved), 5 - 2 * words.len());
                assert_eq!(saved.read().text_runs.len(), 2 - words.len());
            }
        }
    }
}

/// No other program is needed: sent to the back, a word is written into the
/// page's first stream together with its lines.
#[test]
fn the_lines_of_a_word_sent_to_the_back_go_with_it() {
    for reopened in [false, true] {
        for edit in [moved, removed] {
            let mut session = lined();
            let restack = Command::RestackContent {
                runs: vec![run(&session, "world")],
                images: Vec::new(),
                paths: Vec::new(),
                to: Restack::ToBack,
            };
            session.try_record(restack).expect("restacks");
            if reopened {
                session = Session::open(session.save());
            }
            let edit = edit(&session, "world");
            let left = if matches!(edit, Command::RemoveTextRun(_)) {
                3
            } else {
                5
            };
            session.try_record(edit).expect("edits");
            let saved = Session::open(session.save());
            assert_eq!(count(&saved), left);
        }
    }
}
