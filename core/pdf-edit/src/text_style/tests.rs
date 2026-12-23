use super::*;
use crate::fixture::{document_with_content, document_with_streams, helvetica_resources};
use lopdf::{dictionary, Object, Stream};
use pdf_document::{LineAnchor, PageId, Rect, TextRunLook};

const RED: [f64; 3] = [1.0, 0.0, 0.0];

/// A page being styled.
pub(super) struct Sheet {
    pub(super) document: Document,
    pub(super) page: ObjectId,
}

impl Sheet {
    pub(super) fn new(content: &[u8]) -> Self {
        Self::with(content, helvetica_resources())
    }

    pub(super) fn with(content: &[u8], resources: Dictionary) -> Self {
        let (document, page) = document_with_content(content, resources);
        Self { document, page }
    }

    pub(super) fn located(&self) -> LocatedContent {
        read_located_content(&self.document, self.page).expect("the page parses")
    }

    pub(super) fn runs(&self) -> Vec<TextRun> {
        self.located().page_content(PageId(0)).text_runs
    }

    pub(super) fn run(&self, text: &str) -> TextRun {
        let mut runs = self.runs().into_iter();
        runs.find(|run| run.text == text)
            .unwrap_or_else(|| panic!("no {text:?}"))
    }

    pub(super) fn located_run(&self, text: &str) -> LocatedTextRun {
        let mut runs = self.located().text_runs.into_iter();
        runs.find(|run| run.run.text == text).unwrap()
    }

    fn offer(&self, text: &str) -> TextStyleOffer {
        let runs = [self.run(text)];
        text_style_offer(&self.document, self.page, &runs)
            .expect("the run is there")
            .remove(0)
    }

    fn size(&self, text: &str) -> f64 {
        self.offer(text).style.font_size
    }

    pub(super) fn fill_of(&self, text: &str) -> Option<[f64; 3]> {
        let style = self.offer(text).style;
        style.fill_known.then_some(style.fill_rgb)
    }

    fn set(&mut self, texts: &[StyledText], size: Option<f64>, fill: Option<[f64; 3]>) {
        self.try_set(texts, size, fill).expect("the text takes it");
    }

    fn try_set(
        &mut self,
        texts: &[StyledText],
        size: Option<f64>,
        fill: Option<[f64; 3]>,
    ) -> Result<(), EditError> {
        let change = TextChange {
            size,
            fill,
            ..TextChange::default()
        };
        set_text_style(&mut self.document, self.page, texts, change)
    }

    fn style(&mut self, text: &str, size: Option<f64>, fill: Option<[f64; 3]>) {
        let text = StyledText::single(self.run(text));
        self.set(&[text], size, fill);
    }

    /// The whole page as the reader takes it.
    fn texts(&self) -> Vec<StyledText> {
        styled_texts(&self.runs(), &self.runs())
    }

    pub(super) fn look(&self, text: &str) -> TextRunLook {
        crate::text_run_look(&self.document, self.page, &self.run(text))
            .unwrap()
            .look
    }

    pub(super) fn restyle(&mut self, text: &str, to: TextRunLook) {
        let run = self.run(text);
        let from = TextRunLook::default();
        crate::restyle_text_run(&mut self.document, self.page, &run, from, to).unwrap();
    }

    pub(super) fn content(&self) -> String {
        let streams = self.located().streams;
        let bytes: Vec<u8> = streams.into_iter().flat_map(|s| s.bytes).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

pub(super) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

pub(super) fn same(a: Rect, b: Rect) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

pub(super) fn baseline(run: &TextRun) -> f64 {
    run.bbox.y + run.bbox.height / 4.0
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| near(*a, b))
}

/// Every way of showing text, each with something after it that is placed by
/// it: the run grows about its own start and nothing else moves.
#[test]
fn a_run_takes_a_size_and_what_follows_it_stays() {
    let ways: [&[u8]; 8] = [
        b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 100 700 Td [(Hel) -30 (lo)] TJ ( world) Tj 0 -20 Td (below) Tj ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td (Hello) ' ( world) Tj (below) ' ET",
        b"BT /F1 12 Tf 15 TL 100 715 Td 2 1 (Hello) \" ( world) Tj (below) ' ET",
        b"q BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET Q BT /F1 9 Tf 9 9 Td (x) Tj ET",
        b"BT /F1 1 Tf 12 0 0 12 100 700 Tm (Hello) Tj ( world) Tj ET",
        b"2 0 0 2 0 0 cm BT /F1 6 Tf 50 350 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 80 Tz 1 Tc 3 Tw 100 700 Td (Hello) Tj ( world) Tj ET",
    ];
    for way in ways {
        let mut sheet = Sheet::new(way);
        let shown = String::from_utf8_lossy(way);
        let before = sheet.runs();
        assert!(near(sheet.size("Hello"), 12.0), "{shown}");
        for size in [30.0, 7.3, 12.0] {
            sheet.style("Hello", Some(size), None);
            assert!(near(sheet.size("Hello"), size), "{shown}");
            let after = sheet.runs();
            assert_eq!(after.len(), before.len());
            for (after, before) in after.iter().zip(&before) {
                assert_eq!(after.text, before.text);
                assert_eq!(after.resource_font_name, before.resource_font_name);
                if after.text == "Hello" {
                    assert!(near(after.bbox.x, before.bbox.x), "{shown}");
                    assert!(near(baseline(after), baseline(before)), "{shown}");
                    assert!(near(after.bbox.height, size), "{shown}");
                } else {
                    assert!(same(after.bbox, before.bbox), "{shown}: {}", after.text);
                }
            }
        }
        // Back at the size it had, it is as long as it was.
        assert!(same(sheet.run("Hello").bbox, before[0].bbox), "{shown}");
    }
}

/// The letters grow; what `Tc` and `Tw` put between them does not.
#[test]
fn spacing_and_scale_are_left_alone() {
    let mut sheet = Sheet::new(b"BT /F1 12 Tf 50 Tz 2 Tc 5 Tw 100 700 Td (a b) Tj ET");
    let letters = |width: f64| width - 0.5 * (3.0 * 2.0 + 5.0);
    let before = letters(sheet.run("a b").bbox.width);
    sheet.style("a b", Some(24.0), None);
    let style = sheet.offer("a b").style;
    assert!(near(style.char_spacing, 1.0) && near(style.horizontal_scale, 0.5));
    assert!(near(letters(sheet.run("a b").bbox.width), 2.0 * before));
}

#[test]
fn a_run_takes_a_colour_and_the_next_keeps_its_own() {
    let ways: [&[u8]; 5] = [
        b"0 0 1 rg BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        b"0.4 g BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        b"0 0 1 0 k BT /F1 12 Tf 14 TL 100 714 Td (Hello) ' ( world) Tj ET",
        b"/DeviceRGB cs 0 1 0 sc BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
    ];
    for way in ways {
        let mut sheet = Sheet::new(way);
        let before = sheet.runs();
        let next = sheet.fill_of(" world").expect("a colour");
        assert!(close(sheet.fill_of("Hello").unwrap(), next));
        sheet.style("Hello", None, Some([1.0, 0.5, 0.25]));
        assert!(close(sheet.fill_of("Hello").unwrap(), [1.0, 0.5, 0.25]));
        assert!(close(sheet.fill_of(" world").unwrap(), next));
        let boxes = |runs: &[TextRun]| runs.iter().map(|run| run.bbox).collect::<Vec<_>>();
        assert_eq!(
            boxes(&sheet.runs()),
            boxes(&before),
            "a colour moves nothing"
        );
    }
}

/// A colour with no RGB is said to be unknown, can be replaced, and is what
/// the text after it still has.
#[test]
fn an_unreadable_colour_can_be_painted_over_and_comes_back() {
    let separation = vec!["Separation".into(), "Spot".into(), "DeviceCMYK".into()];
    let mut resources = helvetica_resources();
    resources.set(
        "ColorSpace",
        dictionary! { "Cs1" => Object::Array(separation) },
    );
    let mut sheet = Sheet::with(
        b"/Cs1 cs 0.8 scn BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        resources,
    );
    assert_eq!(sheet.fill_of("Hello"), None);
    assert_eq!(sheet.offer("Hello").fill, Ok(()));
    sheet.style("Hello", None, Some(RED));
    assert_eq!(sheet.fill_of("Hello"), Some(RED));
    assert_eq!(sheet.fill_of(" world"), None);
    assert!(sheet.content().contains("/Cs1 cs 0.8 scn"));
}

#[test]
fn a_colour_in_a_profile_is_read_by_its_numbers() {
    let icc = Stream::new(dictionary! { "N" => 3 }, Vec::new());
    let (mut document, page) = document_with_content(
        b"/Cs1 cs 0 0.5 1 sc BT /F1 12 Tf 100 700 Td (Hello) Tj ET",
        helvetica_resources(),
    );
    let profile = document.add_object(icc);
    let spaces = dictionary! { "Cs1" => vec!["ICCBased".into(), profile.into()] };
    let mut resources = helvetica_resources();
    resources.set("ColorSpace", spaces);
    document
        .get_dictionary_mut(page)
        .unwrap()
        .set("Resources", resources);
    let sheet = Sheet { document, page };
    assert_eq!(sheet.fill_of("Hello"), Some([0.0, 0.5, 1.0]));
}

/// A faked bold is thickened in the letters' colour, by a part of their size.
#[test]
fn a_faked_bold_goes_along() {
    let mut sheet = Sheet::new(b"0 0 1 RG 3 w BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET");
    let bold = TextRunLook {
        bold: true,
        italic: true,
        ..TextRunLook::default()
    };
    sheet.restyle("Hello", bold);
    sheet.style("Hello", Some(24.0), Some(RED));
    assert_eq!(sheet.look("Hello"), bold);
    assert_eq!(sheet.look(" world"), TextRunLook::default());
    let state = |text| String::from_utf8(sheet.located_run(text).paint_state).unwrap();
    assert!(
        state("Hello").contains("1 0 0 RG 0.72 w"),
        "{}",
        state("Hello")
    );
    assert!(
        state(" world").contains("0 0 1 RG 3 w"),
        "{}",
        state(" world")
    );

    // An outline in a colour of its own keeps it.
    let mut sheet = Sheet::new(b"0 0 1 RG BT /F1 12 Tf 2 Tr 100 700 Td (Hello) Tj ET");
    sheet.style("Hello", None, Some(RED));
    let state = String::from_utf8(sheet.located_run("Hello").paint_state).unwrap();
    assert!(state.contains("1 0 0 rg 0 0 1 RG"), "{state}");
}

/// The lines under and through a run are found by where they would be drawn,
/// so one left behind would no longer be the run's.
#[test]
fn an_underline_and_a_strike_go_along() {
    let lined = TextRunLook {
        underline: true,
        strike: true,
        ..TextRunLook::default()
    };
    let mut sheet =
        Sheet::new(b"BT /F1 12 Tf 0 1 -1 0 300 300 Tm (Hello) Tj ( world) Tj ET 0 0 9 9 re f");
    sheet.restyle("Hello", lined);
    sheet.style("Hello", Some(40.0), None);
    assert_eq!(sheet.look("Hello"), lined);
    sheet.style("Hello", None, Some(RED));
    assert_eq!(sheet.look("Hello"), lined);
    assert_eq!(sheet.content().matches("1 0 0 rg").count(), 3);
    let paths = sheet.located().paths;
    assert_eq!(paths.len(), 3);
    // Up the page, as long as the word.
    let word = sheet.run("Hello").bbox;
    for line in &paths[1..] {
        assert!(near(line.item.bbox.height, word.height));
        assert!(near(line.item.bbox.width, 2.0));
    }
    sheet.restyle("Hello", TextRunLook::default());
    assert_eq!(sheet.located().paths.len(), 1);
}

#[test]
fn turned_slanted_and_mirrored_text_keeps_its_angle() {
    let matrices = [
        "0.866 0.5 -0.5 0.866 200 300",
        "1 0 0.2126 1 200 300",
        "-1 0 0 1 200 300",
        "1 0 0 -1 200 300",
        "0 2 -1 0 200 300",
    ];
    for matrix in matrices {
        let content = format!("BT /F1 12 Tf {matrix} Tm (Hello) Tj ( world) Tj ET");
        let mut sheet = Sheet::new(content.as_bytes());
        let (before, next) = (sheet.located_run("Hello").placement, sheet.run(" world"));
        let size = sheet.size("Hello") * 2.0;
        sheet.style("Hello", Some(size), Some(RED));
        let after = sheet.located_run("Hello").placement;
        assert_eq!(after.text_matrix, before.text_matrix, "{matrix}");
        assert!(near(sheet.size("Hello"), size), "{matrix}");
        assert!(same(sheet.run(" world").bbox, next.bbox), "{matrix}");
    }
}

/// The runs of a line follow each other; the text after the line does not.
#[test]
fn a_line_of_several_runs_grows_as_one() {
    let mut sheet = Sheet::new(
        b"BT /F1 10 Tf 100 700 Td (one ) Tj (two) Tj 0 -40 Td (far) Tj ET \
          BT /F1 10 Tf 300 700 Td (beside) Tj ET",
    );
    let before = sheet.runs();
    let line = [sheet.run("one "), sheet.run("two")];
    let texts = styled_texts(&before, &line);
    assert_eq!(texts.len(), 1);
    sheet.set(&texts, Some(20.0), None);
    let (one, two) = (sheet.run("one "), sheet.run("two"));
    assert!(near(one.bbox.x, 100.0) && near(baseline(&one), 700.0));
    assert!(near(two.bbox.x, one.bbox.x + one.bbox.width));
    assert!(near(baseline(&two), 700.0));
    for text in ["far", "beside"] {
        let was = before.iter().find(|run| run.text == text).unwrap();
        assert!(same(sheet.run(text).bbox, was.bbox), "{text}");
    }
}

/// The first baseline and the aligned edge stay, and the leading grows with
/// the letters, so the paragraph is still one.
#[test]
fn a_paragraph_keeps_its_first_line_and_its_edge() {
    let width = |text: &str| {
        let sheet = Sheet::new(format!("BT /F1 10 Tf 0 0 Td ({text}) Tj ET").as_bytes());
        sheet.run(text).bbox.width
    };
    let lines = ["a longer first line", "a shorter one", "an end"];
    for (anchor, part) in [
        (LineAnchor::Left, 0.0),
        (LineAnchor::Center, 0.5),
        (LineAnchor::Right, 1.0),
    ] {
        let mut content = String::from("BT /F1 10 Tf ");
        for (line, y) in lines.iter().zip([700, 686, 672]) {
            let x = 300.0 - part * width(line);
            content.push_str(&format!("1 0 0 1 {x} {y} Tm ({line}) Tj "));
        }
        let mut sheet = Sheet::new((content + "ET").as_bytes());
        for size in [15.0, 5.0, 10.0] {
            let texts = sheet.texts();
            assert_eq!(texts.len(), 1, "{anchor:?} {size}");
            assert_eq!(texts[0].anchor, anchor);
            sheet.set(&texts, Some(size), Some(RED));
            for (index, line) in lines.iter().enumerate() {
                let run = sheet.run(line);
                let leading = 1.4 * size;
                assert!(near(baseline(&run), 700.0 - leading * index as f64));
                assert!(
                    near(run.bbox.x + part * run.bbox.width, 300.0),
                    "{anchor:?}"
                );
                assert_eq!(sheet.fill_of(line), Some(RED));
            }
        }
    }
}

/// Text turned a quarter, whose lines stand side by side: they are told
/// along their own baseline, or not at all.
#[test]
fn lines_that_are_none_grow_where_they_stand() {
    let mut sheet =
        Sheet::new(b"BT /F1 12 Tf 0 1 -1 0 300 300 Tm (left) Tj 0 1 -1 0 316 300 Tm (next) Tj ET");
    let runs = sheet.runs();
    let texts = [StyledText {
        lines: vec![runs.clone()],
        anchor: LineAnchor::Center,
    }];
    sheet.set(&texts, Some(24.0), None);
    for (after, before) in sheet.located().text_runs.iter().zip([300.0, 316.0]) {
        assert_eq!(after.placement.text_matrix.e, before);
        assert_eq!(after.placement.text_matrix.f, 300.0);
    }
}

/// `"` sets the spacing of all that follows, also where the run has to be
/// placed outright.
#[test]
fn a_quote_operator_pushed_along_still_sets_the_spacing() {
    let mut sheet =
        Sheet::new(b"BT /F1 12 Tf 100 700 Td (one) Tj 0 TL 3 1 ( two) \" ( three) Tj ET");
    let runs = sheet.runs();
    let text = StyledText {
        lines: vec![vec![runs[1].clone(), runs[2].clone()]],
        anchor: LineAnchor::Right,
    };
    sheet.set(&[text], Some(24.0), None);
    let after = sheet.runs();
    let end = |run: &TextRun| run.bbox.x + run.bbox.width;
    assert!(near(end(&after[2]), end(&runs[2])));
    assert!(near(after[2].bbox.x, end(&after[1])));
    let state = String::from_utf8(sheet.located_run(" three").paint_state).unwrap();
    assert!(state.contains("1 Tc 3 Tw"), "{state}");
}

#[test]
fn what_cannot_be_done_is_refused_whole_and_says_why() {
    let mut type3 = helvetica_resources();
    type3.set(
        "Font",
        dictionary! { "F1" => dictionary! {
            "Type" => "Font", "Subtype" => "Type3", "FirstChar" => 65, "LastChar" => 66,
            "Widths" => vec![500.into(), 500.into()],
            "Encoding" => dictionary! { "Differences" => vec![65.into(), "A".into(), "B".into()] },
        } },
    );
    use TextStyleRefusal::*;
    let cases: [(&[u8], Dictionary, _, _); 5] = [
        (
            b"3 Tr",
            helvetica_resources(),
            Err(Invisible),
            Err(Invisible),
        ),
        (b"7 Tr", helvetica_resources(), Err(Clips), Err(Clips)),
        (b"1 Tr", helvetica_resources(), Ok(()), Err(OutlineOnly)),
        (b"", type3, Err(DrawnGlyphs), Err(DrawnGlyphs)),
        (
            b"0 0 0 0 9 9 Tm",
            helvetica_resources(),
            Err(NoSize),
            Ok(()),
        ),
    ];
    for (state, resources, size, fill) in cases {
        let content = [
            b"BT /F1 12 Tf ",
            state,
            b" (AB) Tj ET BT /F1 9 Tf (BA) Tj ET",
        ]
        .concat();
        let mut sheet = Sheet::with(&content, resources);
        let offer = sheet.offer("AB");
        assert_eq!((offer.size, offer.fill), (size, fill));
        let texts: Vec<_> = sheet.runs().into_iter().map(StyledText::single).collect();
        let before = sheet.content();
        for (asked, refused) in [
            ((Some(20.0), None), size),
            ((None, Some(RED)), fill),
            ((Some(20.0), Some(RED)), size.and(fill)),
        ] {
            let mut copy = Sheet {
                document: sheet.document.clone(),
                page: sheet.page,
            };
            match refused {
                Ok(()) => copy.set(&texts, asked.0, asked.1),
                Err(refusal) => {
                    let error = copy.try_set(&texts, asked.0, asked.1).unwrap_err();
                    assert_eq!(error, EditError::TextStyleRefused(refusal));
                    assert_eq!(copy.content(), before);
                }
            }
        }
        for size in [0.5, 1001.0, f64::NAN, -12.0] {
            let error = sheet.try_set(&texts[1..], Some(size), None).unwrap_err();
            assert_eq!(error, EditError::TextStyleRefused(SizeOutOfRange));
        }
    }
}

/// A page drawing the form `/Fx` by `page_content`.
fn form_page(page_content: &[u8], form_content: &[u8]) -> Sheet {
    let form = Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 700.into()],
            "Resources" => helvetica_resources(),
        },
        form_content.to_vec(),
    );
    let mut resources = helvetica_resources();
    resources.set("XObject", dictionary! { "Fx" => form });
    Sheet::with(page_content, resources)
}

#[test]
fn text_in_a_form_is_changed_there() {
    let mut sheet = form_page(
        b"BT /F1 12 Tf 1 0 0 1 100 600 Tm (page) Tj ET q 1 0 0 1 0 100 cm /Fx Do Q",
        b"BT /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET",
    );
    let next = sheet.run(" it");
    let texts = [
        StyledText::single(sheet.run("in")),
        StyledText::single(sheet.run("page")),
    ];
    sheet.set(&texts, Some(20.0), Some(RED));
    for text in ["in", "page"] {
        assert!(near(sheet.size(text), 20.0));
        assert_eq!(sheet.fill_of(text), Some(RED));
    }
    assert!(same(sheet.run(" it").bbox, next.bbox));
    assert_eq!(sheet.fill_of(" it"), Some([0.0; 3]));
}

/// A form is drawn in the colour it is entered with, and what comes after a
/// recoloured word in it has to go on in that.
#[test]
fn a_form_goes_on_in_the_colour_it_was_drawn_in() {
    let form = b"BT /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET";
    let mut sheet = form_page(b"0 0 1 rg /Fx Do", form);
    assert_eq!(sheet.fill_of("in"), Some([0.0, 0.0, 1.0]));
    sheet.style("in", None, Some(RED));
    assert_eq!(sheet.fill_of(" it"), Some([0.0, 0.0, 1.0]));

    // One that only the page has a name for cannot be put back.
    let mut sheet = form_page(b"/DeviceRGB cs 0 0 1 sc /Fx Do", form);
    assert_eq!(sheet.fill_of("in"), None);
    let refusal = TextStyleRefusal::BorrowedColour;
    assert_eq!(sheet.offer("in").fill, Err(refusal));
    let text = StyledText::single(sheet.run("in"));
    let error = sheet.try_set(&[text], None, Some(RED)).unwrap_err();
    assert_eq!(error, EditError::TextStyleRefused(refusal));
    sheet.style("in", Some(20.0), None);
}

#[test]
fn a_stroke_only_the_page_has_a_name_for_is_not_put_back_as_black() {
    let form = b"BT 2 Tr /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET";
    let page = b"0 g /DeviceRGB CS 0 0 0 SC /Fx Do";
    let mut sheet = form_page(page, form);
    let refusal = TextStyleRefusal::BorrowedColour;
    assert_eq!(sheet.offer("in").fill, Err(refusal));
    assert_eq!(sheet.offer("in").size, Ok(()));
    let text = StyledText::single(sheet.run("in"));
    let error = sheet.try_set(&[text], None, Some(RED)).unwrap_err();
    assert_eq!(error, EditError::TextStyleRefused(refusal));
    // Set again in the form, or not painted, it is no matter.
    for form in [
        &b"0 G BT 2 Tr /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET"[..],
        b"/DeviceGray CS BT 2 Tr /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET",
        b"BT /F1 12 Tf 100 300 Td (in) Tj ( it) Tj ET",
    ] {
        assert_eq!(form_page(page, form).offer("in").fill, Ok(()));
    }
}

#[test]
fn text_in_a_form_drawn_twice_is_refused() {
    let mut sheet = form_page(
        b"/Fx Do q 1 0 0 1 0 100 cm /Fx Do Q",
        b"BT /F1 12 Tf 100 300 Td (in) Tj ET",
    );
    let refusal = TextStyleRefusal::DrawnAgain;
    let offer = sheet.offer("in");
    assert_eq!((offer.size, offer.fill), (Err(refusal), Err(refusal)));
    let text = StyledText::single(sheet.runs().remove(1));
    let error = sheet.try_set(&[text], Some(20.0), None).unwrap_err();
    assert_eq!(error, EditError::TextStyleRefused(refusal));
}

/// Two words over two content streams, in one go; and a run named twice is
/// changed once.
#[test]
fn a_text_over_two_streams_is_changed_in_both() {
    let (document, page) = document_with_streams(
        &[
            b"BT /F1 12 Tf 100 700 Td (Hello) Tj",
            b"( world) Tj (!) Tj ET",
        ],
        helvetica_resources(),
    );
    let mut sheet = Sheet { document, page };
    let texts = [
        StyledText::single(sheet.run("Hello")),
        StyledText::single(sheet.run(" world")),
        StyledText::single(sheet.run("Hello")),
    ];
    let mark = sheet.run("!");
    sheet.set(&texts, Some(9.0), Some(RED));
    assert!(near(sheet.size("Hello"), 9.0) && near(sheet.size(" world"), 9.0));
    assert!(same(sheet.run("!").bbox, mark.bbox));
    assert_eq!(sheet.fill_of("!"), Some([0.0; 3]));
}

/// A font key that takes an escape to write is still the font it was.
#[test]
fn a_font_named_with_an_escape_is_named_so_again() {
    let font = helvetica_resources();
    let font = font.get(b"Font").unwrap().as_dict().unwrap();
    let font = font.get(b"F1").unwrap().clone();
    let resources = dictionary! { "Font" => dictionary! { "F 1" => font } };
    let mut sheet = Sheet::with(
        b"BT /F#201 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET",
        resources,
    );
    sheet.style("Hello", Some(20.0), None);
    assert!(near(sheet.size("Hello"), 20.0) && near(sheet.size(" world"), 12.0));
}
