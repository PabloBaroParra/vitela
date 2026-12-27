//! The underline and strikethrough of a run are shapes of the page, and an
//! edit of the run takes them along when it is saved. Until then the page has
//! to be shown without the ones that go, and with the others where they will
//! be: a line that is still listed can be picked and edited, and is not there.

mod editing_session;

use editing_session::{Session, FIRST};
use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, PathItem, Rect, StyledText, TextRun, TextRunLook};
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
    let mut doc = lopdf::Document::with_version("1.7");
    let pages = doc.new_object_id();
    let content = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
    let font = dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    };
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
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
