//! Paragraphs justified and taken back (#970).

use super::spacing_tests::composite_sheet;
use super::tests::{baseline, near, same, Sheet};
use super::*;
use pdf_document::{LineAlign, LineAnchor, Rect, TextRunLook};

const LINES: [&str; 3] = ["a longer first line", "a shorter once", "an end"];
const LEFT: LineAlign = LineAlign::To(LineAnchor::Left);
const CENTER: LineAlign = LineAlign::To(LineAnchor::Center);
const RIGHT: LineAlign = LineAlign::To(LineAnchor::Right);

fn to(align: LineAlign) -> TextChange {
    let align = Some(align);
    TextChange {
        arrange: Some(Arrange {
            align,
            leading: None,
        }),
        ..TextChange::default()
    }
}

fn spaced(points: f64) -> TextChange {
    TextChange {
        letter_spacing: Some(points),
        ..TextChange::default()
    }
}

fn sized(points: f64) -> TextChange {
    TextChange {
        size: Some(points),
        ..TextChange::default()
    }
}

/// The runs of the page but those that say `after`.
fn body(sheet: &Sheet) -> Vec<TextRun> {
    let mut runs = sheet.runs();
    runs.retain(|run| run.text != "after");
    runs
}

fn change(sheet: &mut Sheet, asked: TextChange) -> Result<(), EditError> {
    change_runs(sheet, &body(sheet), asked)
}

/// As a session records it: a justified paragraph is asked to stay so.
fn change_runs(sheet: &mut Sheet, runs: &[TextRun], asked: TextChange) -> Result<(), EditError> {
    let asked = kept_justified(&sheet.document, sheet.page, runs, asked)?;
    let texts = if asked.arrange.is_some() {
        vec![arranged_text(&sheet.document, sheet.page, runs, asked)?]
    } else {
        sized_texts(&sheet.document, sheet.page, &sheet.runs(), runs)?
    };
    set_text_style(&mut sheet.document, sheet.page, &texts, asked)
}

fn arrange(sheet: &mut Sheet, align: LineAlign) {
    change(sheet, to(align)).expect("it can be arranged");
}

fn offer(sheet: &Sheet) -> ParagraphOffer {
    text_offer(&sheet.document, sheet.page, &body(sheet))
        .expect("the runs are there")
        .paragraph
        .expect("a paragraph")
}

fn boxes(sheet: &Sheet) -> Vec<Rect> {
    sheet.runs().iter().map(|run| run.bbox).collect()
}

fn all_same(a: &[Rect], b: &[Rect]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(*a, *b))
}

/// From the first letter to the last one of each line, as the reader sees it:
/// what comes after the last letter is left out.
fn lines(sheet: &Sheet) -> Vec<(f64, f64)> {
    let mut lines: Vec<(f64, f64, f64)> = Vec::new();
    for run in &sheet.located().text_runs {
        if run.run.text == "after" {
            continue;
        }
        let (at, bbox) = (baseline(&run.run), run.run.bbox);
        let scale = bbox.width / run.placement.advance;
        let Some([before, after]) = run.placement.blanks else {
            continue;
        };
        let from = bbox.x + before.advance * scale;
        let to = bbox.x + bbox.width - after.advance * scale;
        match lines.iter_mut().find(|line| near(line.0, at)) {
            Some(line) => (line.1, line.2) = (line.1.min(from), line.2.max(to)),
            None => lines.push((at, from, to)),
        }
    }
    lines.into_iter().map(|(_, from, to)| (from, to)).collect()
}

fn is_justified(sheet: &Sheet, (from, to): (f64, f64)) -> bool {
    let lines = lines(sheet);
    let (last, full) = lines.split_last().unwrap();
    near(last.0, from)
        && full
            .iter()
            .all(|line| near(line.0, from) && near(line.1, to))
}

const WAYS: [&[u8]; 8] = [
    b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter once) Tj \
      T* (an end) Tj 0 -60 Td (after) Tj ET",
    b"BT /F1 10 Tf 14 TL 100 714 Td (a longer first line) ' (a shorter once) ' (an end) ' \
      0 -60 Td (after) Tj ET",
    b"BT /F1 10 Tf 14 TL 100 714 Td 2 1 (a longer first line) \" 2 1 (a shorter once) \" \
      2 1 (an end) \" 0 -60 Td (after) Tj ET",
    b"BT /F1 10 Tf 100 700 Td (a longer first line) Tj 0 -14 Td (a shorter once) Tj \
      0 -14 TD (an end) Tj 0 -60 Td (after) Tj ET",
    b"0.5 0 0 0.5 10 0 cm BT /F1 1 Tf 20 0 0 20 180 1400 Tm (a longer first line) Tj \
      0 -1.4 TD (a shorter once) Tj T* (an end) Tj T* T* T* T* (after) Tj ET",
    b"q BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj \
      T* [(a sh) -20 (orter ) 15 (once)] TJ ET Q \
      BT /F1 10 Tf 100 672 Td (an end) Tj 0 -60 Td (after) Tj ET",
    b"BT /F1 10 Tf 80 Tz 1 Tc 14 TL 100 700 Td (a longer first line) Tj T* (a shorter once) Tj \
      T* (an end) Tj 0 -60 Td (after) Tj ET",
    b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a ) Tj 1 0 0 rg (shorter) Tj \
      0 g ( once) Tj T* (an end) Tj 0 -60 Td (after) Tj ET",
];

/// Every line but the last from edge to edge, only the spaces wider, and back
/// to what it was, however the lines are shown and whatever comes between.
#[test]
fn the_lines_fill_the_box_and_go_back() {
    for way in WAYS {
        let shown = String::from_utf8_lossy(way);
        let mut sheet = Sheet::new(way);
        let before = boxes(&sheet);
        let own = lines(&sheet);
        assert!(!offer(&sheet).justified, "{shown}");
        for back in [LEFT, CENTER, RIGHT, LEFT] {
            arrange(&mut sheet, LineAlign::Justified);
            assert!(is_justified(&sheet, own[0]), "{shown}: {:?}", lines(&sheet));
            let told = offer(&sheet);
            assert!(told.justified, "{shown}");
            assert_eq!((told.refusal, told.justify_refusal), (None, None));
            for edge in [LineAnchor::Left, LineAnchor::Center, LineAnchor::Right] {
                assert!(!told.is_at(edge.into()), "{edge:?} takes it back");
            }
            assert!(told.is_at(LineAlign::Justified));
            assert!(same(
                *boxes(&sheet).last().unwrap(),
                *before.last().unwrap()
            ));

            arrange(&mut sheet, back);
            let after = lines(&sheet);
            for (after, own) in after.iter().zip(&own) {
                assert!(near(after.1 - after.0, own.1 - own.0), "{back:?} {shown}");
            }
            let told = offer(&sheet);
            assert!(!told.justified && told.is_at(back), "{back:?} {shown}");
        }
        assert!(all_same(&boxes(&sheet), &before), "{shown}");
    }
}

/// Every space of a line is as much wider as the next one, whichever run it
/// is in, and what kerns the letters stays.
#[test]
fn the_room_is_shared_out_over_the_spaces_of_the_line() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a much longer first line) Tj \
          T* [(a ) -40 (sh) -20 (ort )] TJ 1 0 0 rg /F1 10 Tf (one now) Tj 0 g T* (an end) Tj ET",
    );
    let before = sheet.runs();
    let room = {
        let lines = lines(&sheet);
        (lines[0].1 - lines[1].1) / 3.0
    };
    arrange(&mut sheet, LineAlign::Justified);
    let after = sheet.runs();
    assert!(near(after[1].bbox.width, before[1].bbox.width + 2.0 * room));
    assert!(near(after[2].bbox.width, before[2].bbox.width + room));
    assert!(near(after[2].bbox.x, after[1].bbox.x + after[1].bbox.width));
    let content = sheet.content();
    assert!(content.contains("(sh) -20 (ort )"), "{content}");
    assert_eq!(sheet.fill_of("one now"), Some([1.0, 0.0, 0.0]));
}

/// A space of two bytes is one, though `Tw` never reaches it.
#[test]
fn a_composite_font_is_justified_too() {
    let mut sheet = composite_sheet(
        b"BT /F0 10 Tf 14 TL 100 700 Td <0001000100030001000300010001> Tj \
          T* <00010003000200030001> Tj T* <00020003> Tj ET",
    );
    let before = boxes(&sheet);
    let own = lines(&sheet);
    arrange(&mut sheet, LineAlign::Justified);
    assert!(is_justified(&sheet, own[0]), "{:?}", lines(&sheet));
    assert!(offer(&sheet).justified);
    assert_eq!(sheet.runs()[1].text, "A B A");
    arrange(&mut sheet, LEFT);
    assert!(all_same(&boxes(&sheet), &before));
}

/// Set by whoever wrote the file, with `Tw` or with the numbers of a `TJ`: it
/// shows as justified, and another edge takes the wide spaces back to those
/// of the last line. The numbers inside the words stay.
#[test]
fn a_paragraph_the_file_justified_is_recognised_and_taken_back() {
    let natural = lines(&Sheet::new(WAYS[0]));
    for way in by_the_file() {
        for back in [LEFT, CENTER, RIGHT] {
            let mut sheet = Sheet::new(way.as_bytes());
            let told = offer(&sheet);
            assert!(told.justified, "{way}");
            assert_eq!(told.alignment, crate::group::Alignment::Left);
            assert!(!told.is_at(back));
            arrange(&mut sheet, back);
            for (after, own) in lines(&sheet).iter().zip(&natural) {
                assert!(near(after.1 - after.0, own.1 - own.0), "{back:?} {way}");
            }
            let told = offer(&sheet);
            assert!(!told.justified && told.is_at(back), "{back:?} {way}");
            if way.contains("(sh)") {
                assert!(sheet.content().contains("(sh) -20 (ort) 20 (er )"));
            }
            arrange(&mut sheet, LineAlign::Justified);
            assert!(is_justified(&sheet, natural[0]), "{way}");
        }
    }
}

/// Spaces wider all over the text are how it is set, not what fills a line.
#[test]
fn wide_spaces_in_every_line_do_not_justify_it() {
    for state in ["", "3 Tw"] {
        for lines in [
            // The first of two lines is always as wide as both together.
            &["a longer first line", "a shorter once"][..],
            &["a longer first line", "end"],
            // As wide as each other, letter for letter.
            &["one two", "two one"],
            &["one two", "two one", "one"],
            &["one two", "two one", "one two"],
        ] {
            let shown: String = lines
                .iter()
                .map(|line| format!("({line}) Tj T* "))
                .collect();
            let content = format!("BT /F1 10 Tf 14 TL {state} 100 700 Td {shown} ET");
            let mut sheet = Sheet::new(content.as_bytes());
            assert!(!offer(&sheet).justified, "{content}");
            assert!(offer(&sheet).is_at(LEFT), "{content}");
            let before = boxes(&sheet);
            arrange(&mut sheet, LEFT);
            assert!(all_same(&boxes(&sheet), &before), "{content}");
        }
    }
}

/// With no short line at the end every line is full: what tells is that the
/// spaces of one are wider than those of another.
#[test]
fn lines_that_are_all_full_are_justified_when_their_spaces_differ() {
    let natural = lines(&Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter once) Tj ET",
    ));
    let room = (natural[0].1 - natural[1].1) / 2.0;
    let content = format!(
        "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* {room} Tw (a shorter once) Tj ET"
    );
    let mut sheet = Sheet::new(content.as_bytes());
    assert!(offer(&sheet).justified);
    arrange(&mut sheet, LEFT);
    let after = lines(&sheet);
    assert!(near(after[1].1, natural[1].1), "to the space of the font");
    assert!(!offer(&sheet).justified);
}

/// The widest line sets the width, and it can be the last.
#[test]
fn the_last_line_can_be_the_one_the_others_are_brought_to() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a shorter once) Tj T* (a longer last line) Tj ET",
    );
    let (before, own) = (boxes(&sheet), lines(&sheet));
    arrange(&mut sheet, LineAlign::Justified);
    assert!(is_justified(&sheet, own[1]));
    assert!(same(boxes(&sheet)[1], before[1]));
    assert!(offer(&sheet).justified);
    arrange(&mut sheet, LEFT);
    assert!(all_same(&boxes(&sheet), &before));
}

/// Spaces around a line are not seen: they are neither widened nor counted.
#[test]
fn the_spaces_a_line_begins_and_ends_with_stay_as_they_are() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line  ) Tj T* ( a shorter ) Tj (one  ) Tj \
          T* (an end) Tj ET",
    );
    let before = sheet.runs();
    let own = lines(&sheet);
    arrange(&mut sheet, LineAlign::Justified);
    assert!(is_justified(&sheet, own[0]), "{:?}", lines(&sheet));
    let after = sheet.runs();
    assert!(near(after[2].bbox.width, before[2].bbox.width));
    assert!(offer(&sheet).justified);
}

#[test]
fn a_line_that_cannot_be_filled_is_refused() {
    for (short, why) in [
        ("shorter", TextStyleRefusal::NoSpaces),
        ("shorter  ", TextStyleRefusal::NoSpaces),
        ("a b", TextStyleRefusal::GapsTooWide),
    ] {
        let content = format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* ({short}) Tj T* (an end) Tj ET"
        );
        let mut sheet = Sheet::new(content.as_bytes());
        let told = offer(&sheet);
        assert_eq!((told.refusal, told.justify_refusal), (None, Some(why)));
        let mut before = Vec::new();
        sheet.document.clone().save_to(&mut before).unwrap();
        let said = change(&mut sheet, to(LineAlign::Justified));
        assert!(
            matches!(said, Err(EditError::TextStyleRefused(refusal)) if refusal == why),
            "{short}: {said:?}"
        );
        let mut after = Vec::new();
        sheet.document.clone().save_to(&mut after).unwrap();
        assert_eq!(before, after, "{short}");
        arrange(&mut sheet, RIGHT);
    }
}

/// A word as wide as the box has nothing to fill.
#[test]
fn a_full_line_of_one_word_needs_no_spaces() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (incomprehensible) Tj T* (not a small one) Tj T* (end) Tj ET",
    );
    let own = lines(&sheet);
    assert_eq!(offer(&sheet).justify_refusal, None);
    arrange(&mut sheet, LineAlign::Justified);
    assert!(is_justified(&sheet, own[0]));
}

/// Whatever is done to it in between, taking it back leaves the spaces the
/// text would have had without.
#[test]
fn sizes_and_letter_spacings_go_before_and_after() {
    let justified = to(LineAlign::Justified);
    let steps: [&[TextChange]; 7] = [
        &[spaced(1.0), sized(14.0), to(RIGHT), justified, to(LEFT)],
        &[justified, sized(14.0), to(LEFT), spaced(1.0)],
        &[justified, spaced(1.0), to(LEFT), sized(14.0)],
        &[
            justified,
            spaced(1.0),
            justified,
            sized(14.0),
            justified,
            to(LEFT),
        ],
        &[sized(14.0), justified, to(CENTER), spaced(1.0), to(LEFT)],
        &[
            TextChange {
                size: Some(14.0),
                letter_spacing: Some(1.0),
                ..justified
            },
            to(LEFT),
        ],
        &[
            justified,
            TextChange {
                size: Some(14.0),
                letter_spacing: Some(1.0),
                ..to(LEFT)
            },
        ],
    ];
    for way in WAYS.iter().filter(|way| !way.starts_with(b"0.5")) {
        let mut plain = Sheet::new(way);
        change(&mut plain, sized(14.0)).unwrap();
        change(&mut plain, spaced(1.0)).unwrap();
        let wanted = lines(&plain);
        for steps in steps {
            let mut sheet = Sheet::new(way);
            for step in steps {
                change(&mut sheet, *step).expect("takes it");
                if step.arrange == justified.arrange {
                    let (from, _) = lines(&sheet)[0];
                    let ends = lines(&sheet).iter().map(|line| line.1).fold(0.0, f64::max);
                    assert!(is_justified(&sheet, (from, ends)), "{step:?}");
                    assert!(offer(&sheet).justified, "{step:?}");
                }
            }
            for (line, wanted) in lines(&sheet).iter().zip(&wanted) {
                let width = |line: &(f64, f64)| line.1 - line.0;
                assert!(near(width(line), width(wanted)), "{steps:?}");
            }
            let after = |sheet: &Sheet| sheet.run("after").bbox;
            assert!(same(after(&sheet), after(&Sheet::new(way))));
        }
    }
}

/// How wide each line is.
fn widths(sheet: &Sheet) -> Vec<f64> {
    lines(sheet).iter().map(|(from, to)| to - from).collect()
}

fn widest(sheet: &Sheet) -> f64 {
    widths(sheet).into_iter().fold(0.0, f64::max)
}

/// In another size it is as much wider, and still from edge to edge: also
/// where `Tc` or `Tw`, which stay as they are, take part in the width.
#[test]
fn a_justified_paragraph_stays_so_in_another_size() {
    for way in WAYS {
        let shown = String::from_utf8_lossy(way);
        for size in [20.0, 8.0] {
            let mut sheet = Sheet::new(way);
            let factor = size / sheet.runs()[0].bbox.height;
            arrange(&mut sheet, LineAlign::Justified);
            let (from, to) = lines(&sheet)[0];
            let mut bare = Sheet::new(way);
            change(&mut bare, sized(size)).unwrap();
            change(&mut sheet, sized(size)).unwrap();
            let width = ((to - from) * factor).max(widest(&bare));
            // Spacing that does not grow with the letters can leave a short
            // line too much of that: then it is as wide as the longest needs.
            let ends = [width, widest(&bare)].map(|width| from + width);
            let ends = if way.contains(&b'"') {
                &ends[..]
            } else {
                &ends[..1]
            };
            let fills = |to: &f64| is_justified(&sheet, (from, *to));
            assert!(ends.iter().any(fills), "{size} {shown}");
            assert!(offer(&sheet).justified, "{size} {shown}");
            arrange(&mut sheet, LEFT);
            let (now, bare) = (widths(&sheet), widths(&bare));
            assert!(now.iter().zip(&bare).all(|(a, b)| near(*a, *b)), "{shown}");
        }
    }
}

/// With its letters closer it is as wide as it was, and further apart as
/// wide as its longest line comes to be.
#[test]
fn a_justified_paragraph_stays_so_with_another_letter_spacing() {
    for points in [1.0, -0.5] {
        let mut bare = Sheet::new(WAYS[0]);
        let own = lines(&bare)[0];
        change(&mut bare, spaced(points)).unwrap();
        let mut sheet = Sheet::new(WAYS[0]);
        arrange(&mut sheet, LineAlign::Justified);
        change(&mut sheet, spaced(points)).unwrap();
        let end = own.0 + (own.1 - own.0).max(widest(&bare));
        assert!(is_justified(&sheet, (own.0, end)), "{points}");
        assert!(offer(&sheet).justified);
        arrange(&mut sheet, LEFT);
        assert!(all_same(&boxes(&sheet), &boxes(&bare)));
    }
}

/// Where the lines cannot be filled any more it is spaced all the same, from
/// where they start, and what filled them before can still be taken back.
#[test]
fn a_letter_spacing_that_leaves_too_much_room_is_given_all_the_same() {
    for way in [WAYS[0].to_vec(), by_the_file().remove(0).into_bytes()] {
        let mut sheet = Sheet::new(&way);
        arrange(&mut sheet, LineAlign::Justified);
        let before = lines(&sheet);
        change(&mut sheet, spaced(9.0)).unwrap();
        for ((after, before), line) in lines(&sheet).iter().zip(&before).zip(LINES) {
            assert!(near(after.0, before.0));
            assert!(near(after.1, before.1 + 9.0 * (line.len() as f64 - 1.0)));
        }
        let told = offer(&sheet);
        assert!(!told.justified && !told.is_at(LEFT));
        assert_eq!(told.justify_refusal, Some(TextStyleRefusal::GapsTooWide));
        arrange(&mut sheet, LEFT);
        assert!(offer(&sheet).is_at(LEFT));
        let mut plain = Sheet::new(WAYS[0]);
        change(&mut plain, spaced(9.0)).unwrap();
        for (now, plain) in widths(&sheet).iter().zip(widths(&plain)) {
            assert!(near(*now, plain));
        }
    }
}

/// [`WAYS`]' first, its second line filled by whoever wrote it: with `Tw`,
/// with numbers after the spaces, and before them.
fn by_the_file() -> Vec<String> {
    let natural = lines(&Sheet::new(WAYS[0]));
    let room = (natural[0].1 - natural[1].1) / 2.0;
    vec![
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* {room} Tw (a shorter once) Tj \
             0 Tw T* (an end) Tj ET"
        ),
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* \
             [(a ) {0} (sh) -20 (ort) 20 (er ) {0} (once)] TJ T* (an end) Tj ET",
            -100.0 * room
        ),
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* \
             [(a) {0} ( shorter) {0} ( once)] TJ T* (an end) Tj ET",
            -100.0 * room
        ),
    ]
}

/// What the file filled a line with can be taken back whatever was done to
/// the paragraph, or to one line of it, in between.
#[test]
fn what_the_file_justified_can_be_taken_back_after_other_changes() {
    let justified = to(LineAlign::Justified);
    for way in by_the_file() {
        for steps in [
            &[spaced(1.0), justified, to(LEFT)][..],
            &[spaced(1.0), to(LEFT)],
            &[sized(14.0), to(LEFT)],
            &[sized(14.0), spaced(1.0), justified, to(RIGHT), to(LEFT)],
            &[spaced(9.0), to(LEFT), spaced(1.0)],
        ] {
            let (mut sheet, mut plain) = (Sheet::new(way.as_bytes()), Sheet::new(WAYS[0]));
            for step in steps {
                change(&mut sheet, *step).expect("takes it");
                if step.arrange.is_none() {
                    change(&mut plain, *step).expect("takes it");
                }
            }
            for (now, plain) in widths(&sheet).iter().zip(widths(&plain)) {
                assert!(near(*now, plain), "{steps:?} {way}");
            }
            assert!(offer(&sheet).is_at(LEFT), "{steps:?} {way}");
        }
        // One line of it alone, whichever.
        for (at, line) in LINES.iter().enumerate() {
            for back in [&[to(LEFT)][..], &[justified, to(LEFT)]] {
                for asked in [spaced(0.5), sized(10.5)] {
                    let mut sheet = Sheet::new(way.as_bytes());
                    let run = sheet.runs()[at].clone();
                    change_runs(&mut sheet, &[run], asked).unwrap();
                    for step in back {
                        change(&mut sheet, *step).expect("takes it");
                    }
                    let mut plain = Sheet::new(WAYS[0]);
                    let run = plain.runs()[at].clone();
                    change_runs(&mut plain, &[run], asked).unwrap();
                    for (now, plain) in widths(&sheet).iter().zip(widths(&plain)) {
                        assert!(near(*now, plain), "{line} {back:?} {asked:?} {way}");
                    }
                }
            }
        }
    }
}

/// A line that lost what filled it is typed again as wide as any other: no
/// `Tw` is left behind for it.
#[test]
fn a_line_taken_back_and_typed_again_has_the_spaces_of_its_font() {
    for way in by_the_file() {
        for align in [LEFT, LineAlign::Justified] {
            let mut sheet = Sheet::new(way.as_bytes());
            if align == LineAlign::Justified {
                change(&mut sheet, spaced(0.5)).unwrap();
                change(&mut sheet, spaced(0.0)).unwrap();
            } else {
                arrange(&mut sheet, align);
            }
            let line = sheet.runs()[1].clone();
            crate::replace_text_run(&mut sheet.document, sheet.page, &line, "to be or so")
                .expect("retypes");
            let mut plain = Sheet::new(WAYS[0]);
            let line = plain.runs()[1].clone();
            crate::replace_text_run(&mut plain.document, plain.page, &line, "to be or so")
                .expect("retypes");
            assert!(same(boxes(&sheet)[1], boxes(&plain)[1]), "{align:?} {way}");
            assert!(same(boxes(&sheet)[2], boxes(&plain)[2]), "{align:?} {way}");
        }
    }
}

/// The first of two lines is as wide as both of them whatever it says, so
/// only spaces far wider than the other's tell that it was filled.
#[test]
fn kerning_around_a_space_does_not_justify_two_lines() {
    for first in [
        "[(a longer) -30 ( line)]",
        "[(a) -30 ( longer) -30 ( line)]",
        "[(a) 120 ( longer) 120 ( line)]",
        "[(a ) -20 -30 (longer)]",
        "[(a longer) -300 ( line)]",
    ] {
        let content = format!(
            "BT /F1 10 Tf 14 TL 100 700 Td {first} TJ T* (an end) Tj 0 -60 Td (after) Tj ET"
        );
        let mut sheet = Sheet::new(content.as_bytes());
        let before = boxes(&sheet);
        let told = offer(&sheet);
        assert!(!told.justified && told.is_at(LEFT), "{first}");
        arrange(&mut sheet, RIGHT);
        arrange(&mut sheet, LEFT);
        assert!(all_same(&boxes(&sheet), &before), "{first}");
        arrange(&mut sheet, LineAlign::Justified);
        arrange(&mut sheet, LEFT);
        assert!(all_same(&boxes(&sheet), &before), "{first}");
    }
    // As far apart as nothing else sets them.
    let mut sheet =
        Sheet::new(b"BT /F1 10 Tf 14 TL 3 Tw 100 700 Td (a longer line) Tj T* 0 Tw (an end) Tj ET");
    assert!(offer(&sheet).justified);
    arrange(&mut sheet, LEFT);
    assert!(near(
        widths(&sheet)[0],
        widths(&Sheet::new(
            b"BT /F1 10 Tf 14 TL 100 700 Td (a longer line) Tj T* (an end) Tj ET",
        ))[0]
    ));
}

/// Two numbers in a row are some other writer's, with every line full or not.
#[test]
fn two_numbers_in_a_row_are_not_what_fills_a_line() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj \
          T* [(a ) -20 -30 (shorter ) -20 -30 (once)] TJ T* (an end) Tj ET",
    );
    let before = boxes(&sheet);
    let told = offer(&sheet);
    assert!(!told.justified && told.is_at(LEFT));
    arrange(&mut sheet, LineAlign::Justified);
    arrange(&mut sheet, LEFT);
    assert!(all_same(&boxes(&sheet), &before));
}

/// Words put apart with no spaces between them, as TeX does: justified, with
/// nothing to say how far apart they would be otherwise. A column of numbers
/// is as even and is not that.
#[test]
fn words_put_apart_without_spaces_stay_justified() {
    let justified = b"BT /F1 10 Tf 14 TL 100 700 Td [(one) -400 (two) -400 (six)] TJ \
        T* [(two) -400 (one) -400 (six)] TJ T* [(an) -300 (end)] TJ ET";
    let mut sheet = Sheet::new(justified);
    let before = boxes(&sheet);
    let told = offer(&sheet);
    assert!(told.justified);
    assert_eq!(told.edge_refusal, Some(TextStyleRefusal::WordsPutApart));
    assert_eq!((told.refusal, told.justify_refusal), (None, None));
    for edge in [LEFT, CENTER, RIGHT] {
        assert!(matches!(
            change(&mut sheet, to(edge)),
            Err(EditError::TextStyleRefused(TextStyleRefusal::WordsPutApart))
        ));
    }
    assert_eq!(boxes(&sheet), before);

    let mut sheet =
        Sheet::new(b"BT /F1 10 Tf 14 TL 100 700 Td (1234) Tj T* (5678) Tj T* (90) Tj ET");
    let told = offer(&sheet);
    assert!(!told.justified && told.edge_refusal.is_none());
    arrange(&mut sheet, RIGHT);
}

#[test]
fn the_line_under_a_justified_line_is_as_long_as_it() {
    let mut sheet = Sheet::new(WAYS[0]);
    let underline = TextRunLook {
        underline: true,
        ..TextRunLook::default()
    };
    sheet.restyle(LINES[1], underline);
    let plain = sheet.run(LINES[1]).bbox.width;
    for align in [LineAlign::Justified, RIGHT, LineAlign::Justified, LEFT] {
        arrange(&mut sheet, align);
        let located = sheet.located();
        let (line, run) = (located.paths[0].item.bbox, sheet.run(LINES[1]).bbox);
        assert!(
            near(line.x, run.x) && near(line.width, run.width),
            "{align:?}"
        );
        assert_eq!(sheet.look(LINES[1]), underline);
        let is_wider = run.width > plain + 1.0;
        assert_eq!(is_wider, align == LineAlign::Justified);
    }
}

/// A line made bold in between has other letters, and the spaces it was given
/// are still told from its own.
#[test]
fn a_line_made_bold_is_taken_back_and_filled_again() {
    let mut sheet = Sheet::new(WAYS[0]);
    let own = lines(&sheet);
    arrange(&mut sheet, LineAlign::Justified);
    let bold = TextRunLook {
        bold: true,
        ..TextRunLook::default()
    };
    sheet.restyle(LINES[1], bold);
    arrange(&mut sheet, LEFT);
    assert!(near(lines(&sheet)[1].1, own[1].1));
    assert_eq!(sheet.look(LINES[1]), bold);
    arrange(&mut sheet, LineAlign::Justified);
    assert!(is_justified(&sheet, own[0]));
}

/// Three lines, the second a little shorter than the first and brought to its
/// width by the file with narrow numbers, in one run or in two.
fn barely_filled() -> [(String, String); 2] {
    let shape = |second: &str| {
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* {second} T* (an end) Tj ET"
        )
    };
    let plain = shape("(a longcr first linc) Tj");
    let natural = lines(&Sheet::new(plain.as_bytes()));
    let each = (natural[0].1 - natural[1].1) / 3.0;
    assert!(0.2 < each && each < 1.0, "{each}");
    let number = -100.0 * each;
    let one = format!("[(a ) {number} (longcr ) {number} (first ) {number} (linc)] TJ");
    let two =
        format!("[(a ) {number} (longcr ) {number}] TJ 1 0 0 rg [(first ) {number} (linc)] TJ 0 g");
    [
        (shape(&one), plain),
        (
            shape(&two),
            shape("(a longcr ) Tj 1 0 0 rg (first linc) Tj 0 g"),
        ),
    ]
}

/// Changing one run makes only what fills that one this crate's: what fills
/// the others is still the file's, however little it is, and still comes off.
#[test]
fn a_little_that_fills_the_other_lines_comes_off_too() {
    for (way, plain_way) in barely_filled() {
        assert!(offer(&Sheet::new(way.as_bytes())).justified, "{way}");
        // Of a line in two runs the first cannot grow, or it would be over the
        // second, nor can either be of another size: it is no line then.
        let in_two = Sheet::new(way.as_bytes()).runs().len() > LINES.len();
        let cases: &[(usize, TextChange)] = if in_two {
            &[(0, spaced(0.5)), (2, spaced(0.5)), (3, spaced(0.5))]
        } else {
            &[
                (0, spaced(0.5)),
                (0, sized(10.5)),
                (1, spaced(0.5)),
                (1, sized(10.5)),
                (2, spaced(0.5)),
                (2, sized(10.5)),
            ]
        };
        for &(at, asked) in cases {
            for back in [&[to(LEFT)][..], &[to(LineAlign::Justified), to(LEFT)]] {
                let mut sheet = Sheet::new(way.as_bytes());
                let mut plain = Sheet::new(plain_way.as_bytes());
                for sheet in [&mut sheet, &mut plain] {
                    let run = sheet.runs()[at].clone();
                    change_runs(sheet, &[run], asked).unwrap();
                }
                for step in back {
                    change(&mut sheet, *step).expect("takes it");
                }
                for (now, plain) in widths(&sheet).iter().zip(widths(&plain)) {
                    assert!(near(*now, plain), "{at} {asked:?} {back:?} {way}");
                }
            }
        }
    }
}

/// The longest line needs nothing to be full, and what kerns its spaces is
/// not taken for what fills it once another line is changed.
#[test]
fn the_kerning_of_the_longest_line_is_never_what_fills_it() {
    let way = b"BT /F1 10 Tf 14 TL 100 700 Td [(a ) -40 (longer ) -40 (first line)] TJ \
        T* (a shorter once) Tj T* (an end) Tj ET";
    let mut sheet = Sheet::new(way);
    let mut plain = Sheet::new(way);
    arrange(&mut sheet, LineAlign::Justified);
    for sheet in [&mut sheet, &mut plain] {
        let run = sheet.runs()[1].clone();
        change_runs(sheet, &[run], spaced(0.5)).unwrap();
    }
    arrange(&mut sheet, LEFT);
    assert!(all_same(&boxes(&sheet), &boxes(&plain)));
}

/// A paragraph that goes on in the next column has a full last line: it is
/// filled again like the others, every time.
#[test]
fn a_full_last_line_stays_full() {
    let plain = b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter once) Tj ET";
    let natural = lines(&Sheet::new(plain));
    let room = (natural[0].1 - natural[1].1) / 2.0;
    let content = format!(
        "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* {room} Tw (a shorter once) Tj ET"
    );
    for steps in [
        [sized(14.0), sized(12.0)],
        [spaced(0.5), spaced(1.0)],
        [sized(14.0), spaced(0.5)],
        [spaced(-0.5), sized(9.0)],
    ] {
        let (mut sheet, mut bare) = (Sheet::new(content.as_bytes()), Sheet::new(plain));
        for step in steps {
            change(&mut sheet, step).unwrap();
            change(&mut bare, step).unwrap();
            let now = lines(&sheet);
            assert!(near(now[0].0, now[1].0), "{step:?} {now:?}");
            assert!(near(now[0].1, now[1].1), "{step:?} {now:?}");
            assert!(offer(&sheet).justified, "{step:?}");
        }
        arrange(&mut sheet, LEFT);
        for (now, bare) in widths(&sheet).iter().zip(widths(&bare)) {
            assert!(near(*now, bare), "{steps:?}");
        }
    }
}

/// A last line of one word says nothing of its spaces, and may only have the
/// `Tw` of the line above it: no line is made wider to be taken back.
#[test]
fn a_last_word_with_the_spacing_of_the_line_above_widens_nothing() {
    let shape = |second: f64| {
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td 1 Tw (a longer first line) Tj \
             T* {second} Tw (a longcr first linc) Tj T* (end) Tj ET"
        )
    };
    let plain = Sheet::new(shape(1.0).as_bytes());
    let natural = lines(&plain);
    let filled = shape(1.0 + (natural[0].1 - natural[1].1) / 3.0);
    for steps in [
        &[to(LEFT)][..],
        &[to(LEFT), to(LineAlign::Justified), to(LEFT)],
        &[sized(12.0), sized(10.0), to(LEFT)],
        &[spaced(0.5), spaced(0.0), to(LEFT)],
    ] {
        let mut sheet = Sheet::new(filled.as_bytes());
        assert!(offer(&sheet).justified);
        for step in steps {
            change(&mut sheet, *step).unwrap();
        }
        for (now, plain) in widths(&sheet).iter().zip(widths(&plain)) {
            assert!(near(*now, plain), "{now} {plain} {steps:?}");
        }
    }
}

/// A line typed again has no numbers to take back, whatever kerns the last.
#[test]
fn a_line_typed_again_does_not_take_the_kerning_of_the_last() {
    let way = b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter once) Tj \
        T* [(an ) -40 (end)] TJ ET";
    let mut sheet = Sheet::new(way);
    let mut plain = Sheet::new(way);
    arrange(&mut sheet, LineAlign::Justified);
    for sheet in [&mut sheet, &mut plain] {
        let line = sheet.runs()[1].clone();
        crate::replace_text_run(&mut sheet.document, sheet.page, &line, "to be or so").unwrap();
    }
    arrange(&mut sheet, LEFT);
    assert!(all_same(&boxes(&sheet), &boxes(&plain)));
}

/// Also where it was the longest, and needed nothing for it at first.
#[test]
fn a_full_last_line_that_was_the_longest_stays_full() {
    // The last is longer with fewer letters: spaced out, the first is.
    let plain = b"BT /F1 10 Tf 14 TL 100 700 Td (i i illili lil il) Tj T* (MM W mm) Tj ET";
    let natural = widths(&Sheet::new(plain));
    let room = (natural[1] - natural[0]) / 4.0;
    assert!(room > 1.0, "{natural:?}");
    let content = format!(
        "BT /F1 10 Tf 14 TL 100 700 Td {room} Tw (i i illili lil il) Tj T* 0 Tw (MM W mm) Tj ET"
    );
    let mut sheet = Sheet::new(content.as_bytes());
    assert!(offer(&sheet).justified);
    for step in [sized(12.0), spaced(2.0)] {
        change(&mut sheet, step).unwrap();
        let now = widths(&sheet);
        assert!(near(now[0], now[1]), "{step:?} {now:?}");
        assert!(offer(&sheet).justified, "{step:?}");
    }
}

/// `Tw` widens the spaces around a line too, and those stay as they are when
/// it is changed without being filled again.
#[test]
fn the_spaces_around_a_line_keep_their_width_when_it_is_only_spaced() {
    let natural = lines(&Sheet::new(WAYS[0]));
    let room = (natural[0].1 - natural[1].1) / 2.0;
    let space = Sheet::new(b"BT /F1 10 Tf 100 700 Td ( ) Tj ET").located();
    let back = space.text_runs[0].placement.advance + room;
    for (second, letters) in [
        (format!("-{back} 0 Td {room} Tw ( a shorter once) Tj"), 15.0),
        (format!("{room} Tw (a shorter once ) Tj"), 15.0),
    ] {
        let content = format!(
            "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* {second} \
             0 Tw 1 0 0 1 100 672 Tm (an end) Tj ET"
        );
        let mut sheet = Sheet::new(content.as_bytes());
        assert!(offer(&sheet).justified, "{content}");
        let before = sheet.runs()[1].bbox;
        change(&mut sheet, spaced(9.0)).unwrap();
        let after = sheet.runs()[1].bbox;
        assert!(near(after.width, before.width + 9.0 * letters), "{content}");
    }
}

fn in_family(family: FontFamily) -> TextChange {
    TextChange {
        family: Some(family),
        ..TextChange::default()
    }
}

/// Written again in the codes of another font, justified text says the same
/// and still fills its width, and it can be taken back.
#[test]
fn justified_text_stays_so_in_another_family() {
    for way in WAYS {
        let shown = String::from_utf8_lossy(way);
        for family in [FontFamily::TimesRoman, FontFamily::Courier] {
            let mut plain = Sheet::new(way);
            change(&mut plain, in_family(family)).unwrap();
            let mut sheet = Sheet::new(way);
            let said = |sheet: &Sheet| sheet.runs().iter().map(|run| run.text.clone()).collect();
            let before: Vec<String> = said(&sheet);
            arrange(&mut sheet, LineAlign::Justified);
            change(&mut sheet, in_family(family)).unwrap();
            assert_eq!(said(&sheet), before, "{shown}");
            // In Courier the second line comes to be too short to be filled.
            if family == FontFamily::TimesRoman {
                assert!(offer(&sheet).justified, "{shown}");
                assert!(is_justified(&sheet, lines(&sheet)[0]), "{shown}");
            }
            arrange(&mut sheet, LEFT);
            let (now, wanted) = (boxes(&sheet), boxes(&plain));
            assert!(
                all_same(&now, &wanted),
                "{shown} {family:?} {now:?} {wanted:?}"
            );
        }
    }
}

/// Two bytes a letter become one, and `Tw` must not come to reach the spaces.
#[test]
fn a_justified_composite_paragraph_stays_so_in_one_byte() {
    let mut sheet = composite_sheet(
        b"BT /F0 10 Tf 4 Tw 14 TL 100 700 Td <00010002000300010002000300010001> Tj \
          T* <00010002000300010002000300010002> Tj T* <00010002> Tj ET",
    );
    let said = |sheet: &Sheet| sheet.runs().iter().map(|run| run.text.clone()).collect();
    let before: Vec<String> = said(&sheet);
    arrange(&mut sheet, LineAlign::Justified);
    change(&mut sheet, in_family(FontFamily::Helvetica)).unwrap();
    assert_eq!(said(&sheet), before);
    assert!(is_justified(&sheet, lines(&sheet)[0]));
    arrange(&mut sheet, LEFT);
    // Six letters of 667 and two spaces of 278.
    assert!(near(sheet.runs()[0].bbox.width, 45.58));
}

/// A file that filled its lines with `Tw`: one line of it alone gets another
/// family, and what filled them can still be taken back.
#[test]
fn a_line_of_a_justified_file_takes_another_family() {
    let width = |text: &str| {
        let sheet = Sheet::new(format!("BT /F1 10 Tf 0 0 Td ({text}) Tj ET").as_bytes());
        sheet.run(text).bbox.width
    };
    let words = (width(LINES[0]) + 9.0 - width(LINES[1])) / 2.0;
    let mut sheet = Sheet::new(
        format!(
            "BT /F1 10 Tf 14 TL 100 700 Td 3 Tw (a longer first line) Tj \
             T* {words} Tw (a shorter once) Tj T* 0 Tw (an end) Tj ET"
        )
        .as_bytes(),
    );
    assert!(offer(&sheet).justified);
    let runs = sheet.runs();
    change_runs(&mut sheet, &runs[1..2], in_family(FontFamily::Courier)).unwrap();
    let after = sheet.runs();
    assert_eq!(after[1].text, runs[1].text);
    let widened = 14.0 * 6.0 + 2.0 * words;
    assert!(near(after[1].bbox.width, widened), "{:?}", after[1].bbox);
    for at in [0, 2] {
        assert!(same(after[at].bbox, runs[at].bbox));
    }
    // The others too, or they are no paragraph.
    let runs = [after[0].clone(), after[2].clone()];
    change_runs(&mut sheet, &runs, in_family(FontFamily::Courier)).unwrap();
    arrange(&mut sheet, LEFT);
    assert!(near(sheet.runs()[1].bbox.width, 14.0 * 6.0));
}
