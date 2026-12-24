//! The lines of a paragraph put to another edge or another distance (#967).

use super::tests::{baseline, near, same, Sheet};
use super::*;
use crate::fixture::helvetica_resources;
use crate::group::Alignment;
use lopdf::{dictionary, Stream};
use pdf_document::{Arrange, LineAnchor, Rect, TextRunLook};

const LINES: [&str; 3] = ["a longer first line", "a shorter one", "an end"];
const EDGES: [(LineAnchor, Alignment); 3] = [
    (LineAnchor::Left, Alignment::Left),
    (LineAnchor::Center, Alignment::Center),
    (LineAnchor::Right, Alignment::Right),
];

fn to(edge: LineAnchor) -> Arrange {
    Arrange {
        align: Some(edge.into()),
        leading: None,
    }
}

fn apart(leading: f64) -> Arrange {
    Arrange {
        align: None,
        leading: Some(leading),
    }
}

fn change(size: Option<f64>, arrange: Arrange) -> TextChange {
    TextChange {
        size,
        arrange: Some(arrange),
        ..TextChange::default()
    }
}

impl Sheet {
    fn runs_of(&self, texts: &[&str]) -> Vec<TextRun> {
        texts.iter().map(|text| self.run(text)).collect()
    }

    fn arrange_runs(&mut self, runs: &[TextRun], arrange: Arrange) -> Result<(), EditError> {
        let change = change(None, arrange);
        let text = arranged_text(&self.document, self.page, runs, change)?;
        set_text_style(&mut self.document, self.page, &[text], change)
    }

    fn arrange(&mut self, texts: &[&str], arrange: Arrange) {
        let runs = self.runs_of(texts);
        self.arrange_runs(&runs, arrange)
            .expect("it can be arranged");
    }

    fn refuses(&mut self, texts: &[&str], arrange: Arrange, why: TextStyleRefusal) {
        let runs = self.runs_of(texts);
        let mut before = Vec::new();
        self.document.clone().save_to(&mut before).unwrap();
        let said = self.arrange_runs(&runs, arrange);
        assert!(
            matches!(said, Err(EditError::TextStyleRefused(refusal)) if refusal == why),
            "{said:?} is not {why:?}"
        );
        let mut after = Vec::new();
        self.document.clone().save_to(&mut after).unwrap();
        assert_eq!(before, after, "{why:?} changes nothing");
    }

    fn paragraph(&self, texts: &[&str]) -> Option<ParagraphOffer> {
        let runs = self.runs_of(texts);
        text_offer(&self.document, self.page, &runs)
            .expect("the runs are there")
            .paragraph
    }

    fn boxes(&self) -> Vec<Rect> {
        self.runs().iter().map(|run| run.bbox).collect()
    }
}

fn all_same(a: &[Rect], b: &[Rect]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(*a, *b))
}

fn edge_of(edge: LineAnchor, bbox: Rect) -> f64 {
    match edge {
        LineAnchor::Left => bbox.x,
        LineAnchor::Center => bbox.x + bbox.width / 2.0,
        LineAnchor::Right => bbox.x + bbox.width,
    }
}

/// Every way a line can follow the one above, with text after it that is
/// placed by it: each line goes to the edge and back, and that text stays.
#[test]
fn the_lines_go_to_an_edge_of_their_own_box_and_back() {
    let ways: [&[u8]; 6] = [
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj 0 -60 Td (after) Tj ET",
        b"BT /F1 10 Tf 14 TL 100 714 Td (a longer first line) ' (a shorter one) ' (an end) ' \
          0 -60 Td (after) Tj ET",
        b"BT /F1 10 Tf 14 TL 100 714 Td 2 1 (a longer first line) \" 2 1 (a shorter one) \" \
          2 1 (an end) \" 0 -60 Td (after) Tj ET",
        b"BT /F1 10 Tf 100 700 Td (a longer first line) Tj 0 -14 Td (a shorter one) Tj \
          0 -14 TD (an end) Tj 0 -60 Td (after) Tj ET",
        b"0.5 0 0 0.5 10 0 cm BT /F1 1 Tf 20 0 0 20 180 1400 Tm (a longer first line) Tj \
          0 -1.4 TD (a shorter one) Tj T* (an end) Tj T* T* T* T* (after) Tj ET",
        b"q BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* [(a sh) -20 (orter one)] TJ ET Q \
          BT /F1 10 Tf 100 672 Td (an end) Tj 0 -60 Td (after) Tj ET",
    ];
    for way in ways {
        let shown = String::from_utf8_lossy(way);
        let mut sheet = Sheet::new(way);
        let before = sheet.boxes();
        let whole = before[..3]
            .iter()
            .map(|bbox| bbox.width)
            .fold(0.0, f64::max);
        for (edge, read) in [EDGES[2], EDGES[1], EDGES[2], EDGES[0]] {
            sheet.arrange(&LINES, to(edge));
            let after = sheet.boxes();
            for (after, before) in after.iter().zip(&before).take(3) {
                let part = edge_of(
                    edge,
                    Rect {
                        x: 0.0,
                        width: 1.0,
                        ..*after
                    },
                );
                let wanted = before.x + part * (whole - before.width);
                assert!(near(after.x, wanted), "{edge:?} {shown}");
                assert!(near(after.y, before.y) && near(after.width, before.width));
            }
            assert!(same(after[3], before[3]), "{shown}");
            let offer = sheet.paragraph(&LINES).expect("still one paragraph");
            assert_eq!((offer.alignment, offer.refusal), (read, None), "{shown}");
        }
        assert!(all_same(&sheet.boxes(), &before), "{shown}");
    }
}

#[test]
fn the_lines_go_apart_from_the_first_one() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj 0 -60 Td (after) Tj ET",
    );
    let before = sheet.boxes();
    for leading in [20.0, 9.0, 24.0, 14.0] {
        sheet.arrange(&LINES, apart(leading));
        for (index, line) in LINES.iter().enumerate() {
            let run = sheet.run(line);
            assert!(near(baseline(&run), 700.0 - leading * index as f64));
            assert!(near(run.bbox.x, 100.0));
        }
        assert!(same(sheet.run("after").bbox, before[3]));
        let offer = sheet.paragraph(&LINES).expect("still one paragraph");
        assert!(near(offer.leading, leading));
    }
    assert!(all_same(&sheet.boxes(), &before));
}

/// Both at once, and with a size: the edge is that of the lines as they grow.
#[test]
fn a_size_an_edge_and_a_spacing_go_in_one_edit() {
    let mut sheet =
        Sheet::new(b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (an end) Tj ET");
    let arrange = Arrange {
        align: Some(LineAnchor::Right.into()),
        leading: Some(30.0),
    };
    let runs = sheet.runs();
    let asked = change(Some(20.0), arrange);
    let text = arranged_text(&sheet.document, sheet.page, &runs, asked).unwrap();
    set_text_style(&mut sheet.document, sheet.page, &[text], asked).unwrap();
    let after = sheet.runs();
    assert!(near(after[0].bbox.x, 100.0) && near(after[0].bbox.width, 2.0 * runs[0].bbox.width));
    let right = |run: &TextRun| run.bbox.x + run.bbox.width;
    assert!(near(right(&after[0]), right(&after[1])));
    assert!(near(baseline(&after[1]), 670.0));
    // How far apart they may be goes by the size they are given.
    let small = arranged_text(
        &sheet.document,
        sheet.page,
        &after,
        change(Some(10.0), arrange),
    );
    assert!(matches!(
        small,
        Err(EditError::TextStyleRefused(
            TextStyleRefusal::SpacingOutOfRange
        ))
    ));
}

/// A line of several runs moves whole, and not a byte of what it says or how
/// its letters are spaced is touched.
#[test]
fn the_runs_of_a_line_keep_their_distance_and_their_bytes() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj \
          T* 3 Tw [(sp) -120 (aced)] TJ 1 0 0 rg [( o) 35 (ut)] TJ 0 Tw T* (an end) Tj ET",
    );
    let line = ["a longer first line", "spaced", " out", "an end"];
    let before = sheet.boxes();
    sheet.arrange(&line, to(LineAnchor::Right));
    let after = sheet.boxes();
    assert!(near(after[2].x - after[1].x, before[2].x - before[1].x));
    assert!(near(
        after[2].x + after[2].width,
        before[0].x + before[0].width
    ));
    let content = sheet.content();
    for bytes in ["[(sp) -120 (aced)] TJ", "[( o) 35 (ut)] TJ"] {
        assert!(content.contains(bytes), "{content}");
    }
}

#[test]
fn the_lines_under_the_text_go_along() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj ET",
    );
    let lined = TextRunLook {
        underline: true,
        strike: true,
        ..TextRunLook::default()
    };
    sheet.restyle("an end", lined);
    sheet.arrange(&LINES, to(LineAnchor::Right));
    sheet.arrange(&LINES, apart(20.0));
    assert_eq!(sheet.look("an end"), lined);
    let word = sheet.run("an end").bbox;
    let paths = sheet.located().paths;
    assert_eq!(paths.len(), 2);
    for path in paths {
        let line = path.item.bbox;
        assert!(near(line.x, word.x) && near(line.width, word.width));
        assert!(line.y > word.y && line.y < word.y + word.height);
    }
}

/// Lines nearly as wide as each other are within the tolerance of every edge.
#[test]
fn lines_as_good_as_equal_in_width_show_the_edge_they_were_put_to() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (some line) Tj T* (some lines) Tj T* (end) Tj ET",
    );
    let lines = ["some line", "some lines", "end"];
    for (edge, read) in [EDGES[1], EDGES[2], EDGES[0], EDGES[2]] {
        sheet.arrange(&lines, to(edge));
        for part in [&lines[..], &lines[..2]] {
            let selected = sheet.runs_of(part);
            let offer = text_offer(&sheet.document, sheet.page, &selected).unwrap();
            let offer = offer.paragraph.expect("a paragraph");
            assert_eq!(offer.alignment, read, "{part:?}");
            for (_, other) in EDGES {
                assert_eq!(offer.is_at(other.into()), other == read);
            }
        }
        assert_eq!(sheet.paragraph(&lines).unwrap().refusal, None);
        let all = sheet.runs();
        let texts = sized_texts(&sheet.document, sheet.page, &all, &all).unwrap();
        let text = (texts.len(), texts[0].lines.len(), texts[0].anchor);
        assert_eq!(text, (1, 3, edge));
    }
    // Of one width, they are at every edge at once.
    let even = Sheet::new(b"BT /F1 10 Tf 14 TL 100 700 Td (abc) Tj T* (cab) Tj ET");
    let offer = even.paragraph(&["abc", "cab"]).unwrap();
    assert_eq!(offer.alignment, Alignment::Left);
    assert!(EDGES.iter().all(|(_, edge)| offer.is_at((*edge).into())));
}

/// Lines that do not quite end together were not justified, and keep the
/// spaces they were set with.
#[test]
fn text_that_is_not_quite_justified_keeps_its_word_spacing() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* 13.4 Tw (a wide one) Tj \
          0 Tw T* (an end) Tj ET",
    );
    let lines = ["a longer first line", "a wide one", "an end"];
    let width = sheet.run("a wide one").bbox.width;
    let told = sheet.paragraph(&lines).unwrap();
    assert_eq!((told.alignment, told.justified), (Alignment::Left, false));
    sheet.arrange(&lines, to(LineAnchor::Center));
    assert!(near(sheet.run("a wide one").bbox.width, width));
    assert_eq!(
        sheet.paragraph(&lines).unwrap().alignment,
        Alignment::Center
    );
}

/// Spread over the text below, a paragraph can be drawn together again,
/// whichever of the two is painted first.
#[test]
fn a_paragraph_spread_over_the_next_one_comes_back() {
    let one = "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
        T* (an end) Tj ET";
    // Where the last line will land, and a little above it: as its third line
    // that one is then the closer of the two.
    for y in [652.0, 653.0] {
        let next =
            format!("BT /F1 10 Tf 14 TL 100 {y} Td (the next paragraph) Tj T* (and its end) Tj ET");
        for content in [format!("{one} {next}"), format!("{next} {one}")] {
            let mut sheet = Sheet::new(content.as_bytes());
            let before = sheet.boxes();
            sheet.arrange(&LINES, apart(24.0));
            assert!(near(baseline(&sheet.run("an end")), 652.0));
            assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None, "{y}");
            // Part of the way, still over the text it was over.
            sheet.arrange(&LINES, apart(20.0));
            sheet.arrange(&LINES, apart(14.0));
            assert!(all_same(&sheet.boxes(), &before));
        }
    }
}

#[test]
fn only_a_whole_paragraph_of_several_lines_is_arranged() {
    use TextStyleRefusal::NotOneParagraph;
    let content = b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
        T* (an end) Tj ET BT /F1 10 Tf 100 500 Td (alone) Tj ET";
    let mut sheet = Sheet::new(content);
    for part in [
        &["alone"][..],
        &["an end"],
        &["a longer first line", "a shorter one"],
        &["a longer first line", "an end"],
        &["a longer first line", "a shorter one", "an end", "alone"],
    ] {
        sheet.refuses(part, to(LineAnchor::Right), NotOneParagraph);
    }
    // Close enough to be a paragraph, but for the line left out between them.
    let mut close = Sheet::new(
        b"BT /F1 10 Tf 10 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj ET",
    );
    let part = ["a longer first line", "an end"];
    assert!(close.paragraph(&part).is_some(), "read as two lines of one");
    for arrange in [to(LineAnchor::Right), apart(12.0)] {
        close.refuses(&part, arrange, NotOneParagraph);
    }
    // What is no paragraph at all has nothing to show either.
    assert_eq!(sheet.paragraph(&["alone"]), None);
    let part = sheet.paragraph(&["a longer first line", "a shorter one"]);
    assert_eq!(part.expect("two lines").refusal, Some(NotOneParagraph));
}

/// A word in another font splits its line, and what is left of the line would
/// slide over it.
#[test]
fn a_line_that_goes_on_in_other_text_is_refused() {
    let paragraph = "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
        T* (an end) Tj ET";
    let line = Sheet::new(paragraph.as_bytes()).run("a shorter one").bbox;
    let end = line.x + line.width;
    let with = |size: f64, x: f64, y: f64, text: &str| {
        let mut resources = helvetica_resources();
        let mut fonts = resources.get(b"Font").unwrap().as_dict().unwrap().clone();
        let bold = dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
        };
        fonts.set("F2", bold);
        resources.set("Font", fonts);
        let content = format!("{paragraph} BT /F2 {size} Tf {x} {y} Td ({text}) Tj ET");
        Sheet::with(content.as_bytes(), resources)
    };
    for (size, x, y, text) in [
        (10.0, end, 686.0, " bold"),
        (10.0, end + 3.0, 686.0, "bold"),
        (6.0, end, 689.3, "2"),
        (10.0, 86.0, 686.0, "No"),
    ] {
        let mut sheet = with(size, x, y, text);
        for arrange in [to(LineAnchor::Right), apart(20.0)] {
            sheet.refuses(&LINES, arrange, TextStyleRefusal::SharedLine);
        }
        let offer = sheet.paragraph(&LINES).expect("still a paragraph to read");
        assert_eq!(offer.refusal, Some(TextStyleRefusal::SharedLine), "{text}");
    }
    // A blank, and text a column away or on the next line, are no part of it.
    for (x, y, text) in [
        (end, 686.0, " "),
        (end + 40.0, 686.0, "far"),
        (end, 658.0, "low"),
    ] {
        with(10.0, x, y, text).arrange(&LINES, to(LineAnchor::Right));
    }
}

#[test]
fn text_that_is_not_level_is_refused() {
    for matrix in [
        "0 1 -1 0 300 300",
        "-1 0 0 -1 300 300",
        "1 0 0 -1 300 300",
        "-1 0 0 1 300 300",
        "0.999 0.035 -0.035 0.999 100 300",
    ] {
        let content = format!(
            "q {matrix} cm BT /F1 10 Tf 14 TL (a longer first line) Tj T* (a shorter one) Tj \
             T* (an end) Tj ET Q"
        );
        let mut sheet = Sheet::new(content.as_bytes());
        sheet.refuses(&LINES, to(LineAnchor::Right), TextStyleRefusal::NotLevel);
        if let Some(offer) = sheet.paragraph(&LINES) {
            assert_eq!(offer.refusal, Some(TextStyleRefusal::NotLevel), "{matrix}");
        }
    }
    // Slanted letters stand on a level line.
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 1 0 0.2 1 100 300 Tm (a longer first line) Tj T* (an end) Tj ET",
    );
    sheet.arrange(&["a longer first line", "an end"], to(LineAnchor::Right));
}

#[test]
fn text_in_a_form_is_refused() {
    let mut resources = helvetica_resources();
    let form = Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
            "Resources" => helvetica_resources(),
        },
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (an end) Tj ET".to_vec(),
    );
    resources.set("XObject", dictionary! { "Fm" => form });
    let mut sheet = Sheet::with(b"/Fm Do", resources);
    let lines = ["a longer first line", "an end"];
    sheet.refuses(&lines, to(LineAnchor::Right), TextStyleRefusal::InForm);
    let offer = sheet.paragraph(&lines).unwrap();
    assert_eq!(offer.refusal, Some(TextStyleRefusal::InForm));
}

#[test]
fn text_that_takes_no_size_takes_no_arrangement() {
    for (mode, why) in [
        (3, TextStyleRefusal::Invisible),
        (7, TextStyleRefusal::Clips),
    ] {
        let content = format!(
            "BT /F1 10 Tf 14 TL {mode} Tr 100 700 Td (a longer first line) Tj T* (an end) Tj ET"
        );
        let mut sheet = Sheet::new(content.as_bytes());
        let lines = ["a longer first line", "an end"];
        sheet.refuses(&lines, to(LineAnchor::Right), why);
        assert_eq!(sheet.paragraph(&lines).unwrap().refusal, Some(why));
    }
    // Only its outline is painted, which says nothing of where it may go.
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 1 Tr 100 700 Td (a longer first line) Tj T* (an end) Tj ET",
    );
    sheet.arrange(&["a longer first line", "an end"], to(LineAnchor::Right));
}

#[test]
fn lines_too_close_or_too_far_apart_are_refused() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj ET",
    );
    for leading in [0.5, 8.9, 24.1, 500.0] {
        sheet.refuses(&LINES, apart(leading), TextStyleRefusal::SpacingOutOfRange);
    }
    for leading in [9.0, 24.0] {
        sheet.arrange(&LINES, apart(leading));
        assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None, "{leading}");
    }
}

fn clipped(clip: &str) -> Sheet {
    let content = format!(
        "q {clip} W n BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (a shorter one) Tj \
         T* (an end) Tj ET Q"
    );
    Sheet::new(content.as_bytes())
}

#[test]
fn a_line_that_would_leave_its_clip_is_refused() {
    use TextStyleRefusal::Clipped;
    // Room for the lines where they are, and to either side.
    for clip in [
        "90 660 120 60 re",
        "90 660 m 210 660 l 210 720 l 90 720 l h",
        "0 0 600 700 re W n 90 660 120 60 re",
        "0 1 -1 0 0 0 cm 660 -210 60 120 re",
    ] {
        let turned = clip.contains("cm");
        let mut sheet = clipped(clip);
        if turned {
            // The clip was set on a turned page, the text is level again.
            let content = sheet.content().replace("W n BT", "W n 0 -1 1 0 0 0 cm BT");
            sheet = Sheet::new(content.as_bytes());
        }
        assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None, "{clip}");
        sheet.arrange(&LINES, to(LineAnchor::Right));
        sheet.arrange(&LINES, apart(12.0));
        sheet.refuses(&LINES, apart(24.0), Clipped);
    }
    // One line's own clip, as some generators write.
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 100 700 Td (a longer first line) Tj ET \
          q 95 680 50 20 re W n BT /F1 10 Tf 100 686 Td (an end) Tj ET Q",
    );
    let lines = ["a longer first line", "an end"];
    assert_eq!(sheet.paragraph(&lines).unwrap().refusal, None);
    sheet.refuses(&lines, to(LineAnchor::Right), Clipped);
    // What sticks out already may go on doing so.
    let mut sheet = clipped("90 660 120 45 re");
    sheet.arrange(&LINES, to(LineAnchor::Right));
}

/// Whether a line stays inside is only known of a rectangle.
#[test]
fn a_clip_of_another_shape_is_refused() {
    for clip in [
        "0 0 m 600 0 l 300 900 l h",
        "0 0 300 800 re 300 0 300 800 re",
        "0 0 m 600 0 l 600 800 l 0 800 0 400 0 0 c h",
        "0 0 m 600 10 l 590 800 l 0 790 l h",
    ] {
        let mut sheet = clipped(clip);
        let offer = sheet.paragraph(&LINES).unwrap();
        assert_eq!(offer.refusal, Some(TextStyleRefusal::Clipped), "{clip}");
        sheet.refuses(&LINES, to(LineAnchor::Right), TextStyleRefusal::Clipped);
    }
    let mut sheet = Sheet::new(
        b"BT /F1 90 Tf 7 Tr 50 650 Td (WWW) Tj ET \
          BT 0 Tr /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (an end) Tj ET",
    );
    let lines = ["a longer first line", "an end"];
    sheet.refuses(&lines, to(LineAnchor::Right), TextStyleRefusal::Clipped);
}

/// An edit that is replayed on a page where it does not fit is an error, and
/// never one that quietly leaves the lines where they are.
#[test]
fn lines_that_are_none_are_an_error_and_not_left_alone() {
    let mut sheet =
        Sheet::new(b"BT /F1 12 Tf 0 1 -1 0 300 300 Tm (left) Tj 0 1 -1 0 316 300 Tm (next) Tj ET");
    let texts = [StyledText {
        lines: vec![sheet.runs()],
        anchor: LineAnchor::Left,
    }];
    let before = sheet.content();
    let arrange = change(None, to(LineAnchor::Right));
    let said = set_text_style(&mut sheet.document, sheet.page, &texts, arrange);
    assert!(said.is_err());
    assert_eq!(sheet.content(), before);
}

const PARAGRAPH: &str = "BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj \
    T* (a shorter one) Tj T* (an end) Tj ET";

/// [`PARAGRAPH`] and `text` in another font, at `x` and `y`.
fn beside_other(x: f64, y: f64, text: &str) -> Sheet {
    let mut resources = helvetica_resources();
    let mut fonts = resources.get(b"Font").unwrap().as_dict().unwrap().clone();
    let bold = dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
    };
    fonts.set("F2", bold);
    resources.set("Font", fonts);
    let content = format!("{PARAGRAPH} BT /F2 10 Tf {x} {y} Td ({text}) Tj ET");
    Sheet::with(content.as_bytes(), resources)
}

/// Painted again a hair away, all of it or a word, as one run or several.
#[test]
fn a_paragraph_painted_twice_is_refused() {
    use TextStyleRefusal::PaintedTwice;
    let start = |text: &str| {
        let content = format!("BT /F1 10 Tf 100 700 Td ({text}) Tj ET");
        Sheet::new(content.as_bytes()).runs()[0].bbox.width + 100.0
    };
    let copies = [
        "BT /F1 10 Tf 14 TL 100.3 700 Td (a longer first line) Tj T* (a shorter one) Tj \
         T* (an end) Tj ET"
            .to_string(),
        "BT /F1 10 Tf 100 685.5 Td (a sh) Tj (orter one ) Tj ET".to_string(),
        format!(
            "BT /F1 10 Tf {} 700 Td (first) Tj ET",
            start("a longer ") + 0.3
        ),
        "3 Tr BT /F1 10 Tf 100 672 Td (an end) Tj ET".to_string(),
        "BT /F1 10 Tf 100 672.3 Td (an end and more) Tj ET".to_string(),
    ];
    for copy in copies {
        // The copy may be under the text or over it.
        for content in [
            format!("{PARAGRAPH} {copy}"),
            format!("q {copy} Q {PARAGRAPH}"),
        ] {
            let mut sheet = Sheet::new(content.as_bytes());
            let all = sheet.runs();
            let first = if content.starts_with('q') {
                all.len() - 3
            } else {
                0
            };
            let runs = all[first..first + 3].to_vec();
            for arrange in [to(LineAnchor::Right), apart(20.0)] {
                let said = sheet.arrange_runs(&runs, arrange);
                assert!(
                    matches!(said, Err(EditError::TextStyleRefused(PaintedTwice))),
                    "{said:?} {copy}"
                );
            }
            let offer = text_offer(&sheet.document, sheet.page, &runs).unwrap();
            assert_eq!(offer.paragraph.unwrap().refusal, Some(PaintedTwice));
            // Both together are two paragraphs, or a line and one.
            let said = sheet.arrange_runs(&all, to(LineAnchor::Right));
            assert!(
                matches!(said, Err(EditError::TextStyleRefused(_))),
                "{copy}"
            );
            assert_eq!(sheet.runs(), all, "nothing moved");
        }
    }
}

/// Where the letters of each run begin and end, the spaces around them and
/// what a `TJ` puts after them left out.
fn letters(sheet: &Sheet, around: [(f64, f64); 3]) -> Vec<Rect> {
    let runs = sheet.runs();
    let ends = runs.iter().zip(around);
    ends.map(|(run, (before, after))| Rect {
        x: run.bbox.x + before,
        width: run.bbox.width - before - after,
        ..run.bbox
    })
    .collect()
}

/// A reader does not see the spaces a line ends in, nor those that push it in.
#[test]
fn the_letters_are_put_to_the_edge_and_not_the_spaces_around_them() {
    const SPACE: f64 = 2.78;
    let content = b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line  ) Tj \
        T* ( a shorter one ) Tj T* [(an end) -300 ( ) -400] TJ ET";
    let around = [(0.0, 2.0 * SPACE), (SPACE, SPACE), (0.0, 7.0 + SPACE)];
    let texts = ["a longer first line  ", " a shorter one ", "an end "];
    let mut sheet = Sheet::new(content);
    for (edge, read) in [EDGES[2], EDGES[1], EDGES[0], EDGES[2]] {
        sheet.arrange(&texts, to(edge));
        let seen = letters(&sheet, around);
        for line in &seen {
            assert!(
                near(edge_of(edge, *line), edge_of(edge, seen[0])),
                "{edge:?}"
            );
        }
        assert!(near(seen[0].x, 100.0), "the longest stays");
        let offer = sheet.paragraph(&texts).unwrap();
        assert_eq!((offer.alignment, offer.refusal), (read, None));
        for (_, other) in EDGES {
            assert_eq!(offer.is_at(other.into()), other == read);
        }
    }
}

/// Nor what `Tc` puts after the last letter.
#[test]
fn the_space_after_the_last_letter_is_not_part_of_the_line() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* 2 Tc (an end) Tj ET",
    );
    sheet.arrange(&["a longer first line", "an end"], to(LineAnchor::Right));
    let ends = sheet.boxes().into_iter().map(|bbox| bbox.x + bbox.width);
    let ends: Vec<f64> = ends.collect();
    assert!(near(ends[0], ends[1] - 2.0), "{ends:?}");
}

/// Lines put to an edge by the spaces in them are there already, however
/// their boxes end.
#[test]
fn lines_already_at_an_edge_to_the_eye_are_not_moved_off_it() {
    let bare = Sheet::new(PARAGRAPH.as_bytes());
    let widths: Vec<f64> = bare.boxes().iter().map(|bbox| bbox.width).collect();
    let space = 2.78;
    for (edge, read) in [EDGES[1], EDGES[2]] {
        let part = edge_of(
            edge,
            Rect {
                x: 0.0,
                width: 1.0,
                ..bare.boxes()[0]
            },
        );
        let x =
            |line: usize, before: f64| 100.0 + part * (widths[0] - widths[line]) - before * space;
        let content = format!(
            "BT /F1 10 Tf {} 700 Td (a longer first line   ) Tj ET \
             BT /F1 10 Tf {} 686 Td (  a shorter one) Tj ET \
             BT /F1 10 Tf {} 672 Td (an end ) Tj ET",
            x(0, 0.0),
            x(1, 2.0),
            x(2, 0.0)
        );
        let texts = ["a longer first line   ", "  a shorter one", "an end "];
        let mut sheet = Sheet::new(content.as_bytes());
        let before = sheet.boxes();
        let offer = sheet.paragraph(&texts).expect("a paragraph to the eye");
        assert_eq!(offer.alignment, read);
        assert!(offer.is_at(read.into()));
        sheet.arrange(&texts, to(edge));
        assert!(all_same(&sheet.boxes(), &before), "{edge:?}");
    }
}

/// A first line pushed in by spaces still belongs to the paragraph.
#[test]
fn an_indent_made_of_spaces_does_not_split_the_paragraph() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (    a longer first line) Tj T* (a shorter one) Tj \
          T* (an end) Tj ET",
    );
    let texts = ["    a longer first line", "a shorter one", "an end"];
    let offer = sheet.paragraph(&texts).expect("one paragraph");
    assert_eq!((offer.alignment, offer.refusal), (Alignment::Left, None));
    sheet.arrange(&texts, apart(20.0));
    sheet.arrange(&texts, to(LineAnchor::Right));
}

/// The page as `boxes` has it, set on the page tree above it.
fn on_a_page(boxes: &[(&str, [i64; 4])], at: (f64, f64)) -> Sheet {
    let content = PARAGRAPH.replace("100 700", &format!("{} {}", at.0, at.1));
    let mut sheet = Sheet::new(content.as_bytes());
    let page = sheet.document.get_dictionary(sheet.page).unwrap();
    let parent = page.get(b"Parent").unwrap().as_reference().unwrap();
    let page = sheet.document.get_object_mut(sheet.page).unwrap();
    page.as_dict_mut().unwrap().remove(b"MediaBox");
    let parent = sheet.document.get_object_mut(parent).unwrap();
    for (key, numbers) in boxes {
        let numbers: Vec<lopdf::Object> = numbers.iter().map(|&it| it.into()).collect();
        parent.as_dict_mut().unwrap().set(*key, numbers);
    }
    sheet
}

#[test]
fn a_line_that_would_leave_the_page_is_refused() {
    use TextStyleRefusal::Clipped;
    let media = ("MediaBox", [0, 0, 612, 792]);
    let off_origin = ("MediaBox", [-50, 500, 400, 900]);
    let crop = ("CropBox", [90, 540, 300, 900]);
    for (boxes, bottom) in [
        (&[media][..], 0.0),
        (&[off_origin], 500.0),
        (&[media, crop], 540.0),
    ] {
        // Room for the last line at 14 apart, and at 16.
        let mut sheet = on_a_page(boxes, (100.0, bottom + 35.0));
        assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None);
        sheet.arrange(&LINES, to(LineAnchor::Right));
        sheet.arrange(&LINES, apart(16.0));
        sheet.refuses(&LINES, apart(17.0), Clipped);
        sheet.arrange(&LINES, apart(12.0));
    }
    // To the side: the first line reaches over the edge, and only it.
    let narrow = [media, ("CropBox", [90, 0, 170, 792])];
    let mut sheet = on_a_page(&narrow, (100.0, 700.0));
    sheet.refuses(&LINES, to(LineAnchor::Right), Clipped);
    sheet.arrange(&LINES, apart(20.0));
    // What is outside already is no worse off anywhere.
    let mut sheet = on_a_page(&[media], (100.0, -20.0));
    sheet.arrange(&LINES, apart(20.0));
    sheet.arrange(&LINES, to(LineAnchor::Right));
}

/// A space at the end of a line cannot be cut off.
#[test]
fn only_what_is_seen_has_to_stay_on_the_page() {
    let mut sheet = on_a_page(&[("MediaBox", [0, 0, 185, 792])], (100.0, 700.0));
    let content = sheet.content().replace("(an end)", "(an end    )");
    let page = sheet.document.get_dictionary(sheet.page).unwrap();
    let stream = page.get(b"Contents").unwrap().as_reference().unwrap();
    let stream = sheet.document.get_object_mut(stream).unwrap();
    stream
        .as_stream_mut()
        .unwrap()
        .set_plain_content(content.into_bytes());
    let texts = [LINES[0], LINES[1], "an end    "];
    sheet.arrange(&texts, to(LineAnchor::Right));
}

/// A line in another font between the lines, whether it is there now or the
/// lines would go around it.
#[test]
fn text_between_the_lines_is_refused() {
    use TextStyleRefusal::InTheWay;
    let content = |second: f64, other: f64| {
        let mut sheet = beside_other(100.0, other, "in between");
        let texts = ["a longer first line", "a shorter one"];
        // Only two lines, and the second one lower.
        let content = sheet.content().replace(
            "T* (a shorter",
            &format!("0 {} Td (a shorter", second - 700.0),
        );
        let content = content.replace("T* (an end) Tj ", "");
        let page = sheet.document.get_dictionary(sheet.page).unwrap();
        let stream = page.get(b"Contents").unwrap().as_reference().unwrap();
        let stream = sheet.document.get_object_mut(stream).unwrap();
        stream
            .as_stream_mut()
            .unwrap()
            .set_plain_content(content.into_bytes());
        (sheet, texts)
    };
    let (mut sheet, texts) = content(676.0, 688.0);
    for arrange in [to(LineAnchor::Right), apart(14.0), apart(20.0), apart(9.0)] {
        sheet.refuses(&texts, arrange, InTheWay);
    }
    assert_eq!(sheet.paragraph(&texts).unwrap().refusal, Some(InTheWay));
    // Below them now, between them after.
    let (mut sheet, texts) = content(690.0, 680.0);
    assert_eq!(sheet.paragraph(&texts).unwrap().refusal, None);
    sheet.arrange(&texts, to(LineAnchor::Right));
    sheet.refuses(&texts, apart(24.0), InTheWay);
    // On what follows below is where a line may go.
    sheet.arrange(&texts, apart(19.0));
    sheet.arrange(&texts, apart(10.0));
}

/// A watermark lies over the lines before and after: it is not between them.
#[test]
fn a_watermark_over_the_lines_is_not_in_the_way() {
    for watermark in [
        "BT /F1 100 Tf 60 680 Td (DRAFT) Tj ET",
        "BT /F1 100 Tf 60 690 Td (DRAFT) Tj ET",
        "BT /F1 100 Tf 0.7071 0.7071 -0.7071 0.7071 130 600 Tm (DRAFT) Tj ET",
        "BT /F1 100 Tf 0.7071 0.7071 -0.7071 0.7071 130 625 Tm (DRAFT) Tj ET",
        "BT /F1 100 Tf 0.7071 0.7071 -0.7071 0.7071 165 625 Tm (DRAFT) Tj ET",
    ] {
        for content in [
            format!("{PARAGRAPH} {watermark}"),
            format!("{watermark} {PARAGRAPH}"),
        ] {
            let mut sheet = Sheet::new(content.as_bytes());
            let over = sheet.run("DRAFT").bbox;
            assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None, "{over:?}");
            for arrange in [to(LineAnchor::Right), apart(20.0), apart(12.0)] {
                sheet.arrange(&LINES, arrange);
            }
            assert!(same(sheet.run("DRAFT").bbox, over));
        }
    }
}

/// To the right of a short line there may be something else.
#[test]
fn a_line_is_not_put_over_text_that_was_clear_of_it() {
    let mut sheet = beside_other(158.0, 672.0, "note");
    assert_eq!(sheet.paragraph(&LINES).unwrap().refusal, None);
    let before = sheet.boxes();
    sheet.refuses(&LINES, to(LineAnchor::Right), TextStyleRefusal::InTheWay);
    assert!(all_same(&sheet.boxes(), &before));
    // Clear of the lines, it is no matter.
    let mut sheet = beside_other(300.0, 672.0, "note");
    sheet.arrange(&LINES, to(LineAnchor::Right));
    sheet.arrange(&LINES, apart(20.0));
}

/// What only some spacings run into does not stop the others.
#[test]
fn text_beside_a_short_line_leaves_the_spacings_that_clear_it() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 14 TL 100 700 Td (a longer first line) Tj T* (an end) Tj \
          T* (a shorter one) Tj ET BT /F1 10 Tf 145 686 Td (no) Tj ET",
    );
    let texts = ["a longer first line", "an end", "a shorter one"];
    assert_eq!(sheet.paragraph(&texts).unwrap().refusal, None);
    sheet.refuses(&texts, apart(9.0), TextStyleRefusal::InTheWay);
    sheet.arrange(&texts, apart(15.0));
}

/// Lines with others beside them in every row keep their rows: they go to an
/// edge of their own box, and no closer or further apart.
fn keeps_its_rows(content: &str, texts: &[&str]) {
    use TextStyleRefusal::TextBeside;
    let mut sheet = Sheet::new(content.as_bytes());
    let count = texts.len();
    let before = sheet.boxes();
    let whole = before[..count].iter().map(|bbox| bbox.width);
    let whole = whole.fold(0.0, f64::max);
    for (edge, read) in [EDGES[2], EDGES[1], EDGES[0], EDGES[2]] {
        let offer = sheet.paragraph(texts).unwrap();
        assert_eq!(
            (offer.refusal, offer.spacing_refusal),
            (None, Some(TextBeside))
        );
        sheet.arrange(texts, to(edge));
        assert_eq!(sheet.paragraph(texts).unwrap().alignment, read);
        let after = sheet.boxes();
        assert!(all_same(&after[count..], &before[count..]), "{edge:?}");
        for (after, before) in after[..count].iter().zip(&before) {
            assert!(near(after.y, before.y));
            assert!(after.x > 100.0 - 1e-6 && after.x + after.width < 100.0 + whole + 1e-6);
        }
        for leading in [12.0, 20.0] {
            sheet.refuses(texts, apart(leading), TextBeside);
        }
        let both = Arrange {
            align: Some(LineAnchor::Left.into()),
            leading: Some(20.0),
        };
        sheet.refuses(texts, both, TextBeside);
    }
}

#[test]
fn the_cells_of_a_table_are_aligned_and_keep_their_rows() {
    let cells = "BT /F1 10 Tf 14 TL 100 700 Td (Window) Tj T* (Door) Tj ET \
        BT /F1 10 Tf 14 TL 200 700 Td (450) Tj T* (890) Tj ET";
    keeps_its_rows(cells, &["Window", "Door"]);
    // With one row of them only, there is no other row to keep.
    let mut sheet = Sheet::new(cells.replace(" T* (890) Tj", "").as_bytes());
    let texts = ["Window", "Door"];
    assert_eq!(sheet.paragraph(&texts).unwrap().spacing_refusal, None);
    sheet.arrange(&texts, to(LineAnchor::Right));
    sheet.arrange(&texts, apart(20.0));
}

#[test]
fn a_column_of_prose_is_aligned_and_the_other_stays() {
    let columns = format!(
        "{PARAGRAPH} BT /F1 10 Tf 14 TL 300 700 Td (the other column) Tj T* (goes on beside) Tj \
         T* (this one) Tj ET"
    );
    keeps_its_rows(&columns, &LINES);
}

/// Within what reads as one spacing the lines can still differ.
#[test]
fn uneven_lines_say_so_and_are_evened_out() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 100 700 Td (a longer first line) Tj 0 -14 Td (a shorter one) Tj \
          0 -13 Td (an end) Tj ET",
    );
    let offer = sheet.paragraph(&LINES).unwrap();
    assert!(near(offer.leading, 13.5) && !offer.is_evenly_spaced());
    sheet.arrange(&LINES, apart(13.5));
    assert!(near(baseline(&sheet.run("a shorter one")), 686.5));
    let offer = sheet.paragraph(&LINES).unwrap();
    assert!(near(offer.leading, 13.5) && offer.is_evenly_spaced());
}

/// The edges are told by all of the lines, and one they line up on exactly
/// goes before one they are only near: not so the page's own grouping.
#[test]
fn the_edge_of_the_selected_lines_is_told_by_all_of_them() {
    let sheet = |lines: &[f64]| {
        let texts = ["a longer first line", "a longer first lime", "an end"];
        let content: String = (lines.iter().zip(texts).enumerate())
            .map(|(at, (x, text))| {
                let y = 700.0 - 14.0 * at as f64;
                format!("BT /F1 10 Tf {x} {y} Td ({text}) Tj ET ")
            })
            .collect();
        (Sheet::new(content.as_bytes()), texts)
    };
    let (measured, texts) = sheet(&[100.0, 100.0, 100.0]);
    let [first, second, end] = texts.map(|text| measured.run(text).bbox.width);
    assert!((first - second).abs() > 0.2 && (first - second).abs() < 10.0);
    for (edge, read) in EDGES {
        let part = [0.0, 0.5, 1.0][read as usize];
        let at = [first, second, end].map(|width| 100.0 + part * (first - width));
        let (three, texts) = sheet(&at);
        let offer = three.paragraph(&texts).expect("one paragraph");
        assert_eq!((offer.alignment, offer.refusal), (read, None), "{edge:?}");
        assert_eq!(three.paragraph(&texts[..2]).unwrap().alignment, read);
    }
}

/// Text the page reads as aligned left grows to the right, whatever other edge
/// its lines are at as well: justified under an indent of spaces, two of
/// nearly one width, or a last one that happens to be in the middle.
#[test]
fn a_size_keeps_the_left_edge_the_page_reads() {
    let width = |text: &str| {
        let content = format!("BT /F1 10 Tf 100 700 Td ({text}) Tj ET");
        Sheet::new(content.as_bytes()).runs()[0].bbox.width
    };
    let (long, near, end) = ("a longer first line", "a longer first lime", "an end");
    let gap = (width("    a longer first line") - width("a full") - width("line")) * 100.0;
    let line = |x: f64, y: f64, shown: &str| format!("BT /F1 10 Tf {x} {y} Td {shown} TJ ET ");
    let plain = |x: f64, y: f64, text: &str| line(x, y, &format!("[({text})]"));
    let (wide, less) = if width(long) > width(near) {
        (long, near)
    } else {
        (near, long)
    };
    let off = width(wide) - width(less);
    assert!(off > 0.2 && off < 5.0);
    let justified = line(100.0, 700.0, "[(    a longer first line)]")
        + &line(100.0, 686.0, &format!("[(a full) {} (line)]", -gap));
    let nearly = plain(100.0 + off, 700.0, less) + &plain(100.0, 686.0, wide);
    let middle = plain(100.0, 700.0, long)
        + &plain(100.0, 686.0, long)
        + &plain(100.0 + (width(long) - width(end)) / 2.0, 672.0, end);
    for content in [justified, nearly, middle] {
        let mut sheet = Sheet::new(content.as_bytes());
        let before = sheet.runs();
        let texts = sized_texts(&sheet.document, sheet.page, &before, &before).unwrap();
        assert_eq!(texts, styled_texts(&before, &before), "{content}");
        let page = sheet.page;
        let bigger = TextChange {
            size: Some(15.0),
            ..TextChange::default()
        };
        set_text_style(&mut sheet.document, page, &texts, bigger).unwrap();
        for (now, was) in sheet.boxes().iter().zip(&before) {
            assert!(super::tests::near(now.x, was.bbox.x), "{content}");
        }
    }
}

/// A line of bigger type between them is text like any other, also where it
/// is so tight that their boxes meet.
#[test]
fn bigger_type_between_the_lines_is_in_the_way() {
    use TextStyleRefusal::InTheWay;
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 100 700 Td (a longer first line) Tj 0 -24 Td (an end) Tj ET \
          BT /F1 16 Tf 100 688 Td (Title) Tj ET",
    );
    let texts = ["a longer first line", "an end"];
    assert_eq!(sheet.paragraph(&texts).unwrap().refusal, Some(InTheWay));
    for arrange in [apart(14.0), apart(9.0), apart(20.0), to(LineAnchor::Right)] {
        sheet.refuses(&texts, arrange, InTheWay);
    }
}
