//! Which text on a page new text typed next to it looks like (#974).
//!
//! It is the one nearest to where the reader pressed, as long as that is
//! within a few of its own lines: a heading reaches further than a footnote.
//! A text that would make the new one unreadable, or that nobody would call
//! the text of the page, is passed over for the next one.

mod composite;
pub(crate) use composite::is_vertical;

use lopdf::{Dictionary, Document, Object, ObjectId};
use pdf_document::{Affine, FontKind, PageId, Rect, Rotation, TextPaint, TextRun};

use crate::edit::scope_resources;
use crate::encoding::fallback::is_fallback_resource;
use crate::encoding::tables::STANDARD_14;
use crate::encoding::{resolve_font, resolved_name};
use crate::error::EditError;
use crate::insert::is_standard_font;
use crate::insert_painted::painted_text_bbox;
use crate::parse::{
    read_located_content, tokenize, LocatedContent, LocatedTextRun, Matrix, Operand,
};
use crate::style::{
    dictionary_at, font_dictionary, font_program, located_style, visible_size, FontProgram,
    PaintState, TextRunStyle,
};
use crate::text_style::allowed;

/// How many of a text's own lines away from it new text still looks like it.
const NEAR_LINES: f64 = 3.0;

/// How much of the box of a line is under what its letters stand on.
const BELOW_THE_LINE: f64 = 0.25;

/// Before the name of a standard font, that of one a new text brings along. No
/// other font goes by it, so two such texts never mean two fonts.
const OWN_FONT_PREFIX: &str = "VText.";

/// What is let through of less than this is not seen: a step of 8 bits.
const UNSEEN: f64 = 1.0 / 255.0;

/// A text on the page, and the look of it that new text can take.
#[derive(Debug, Clone, PartialEq)]
pub struct TextModel {
    /// The text itself, as the page paints it.
    pub run: TextRun,
    /// That of text written like it: of one in a composite font, the font is
    /// the standard one it is closest to.
    pub style: TextRunStyle,
    /// The program of its font, for a shell to draw with; `None` for a font
    /// that new text is not written in.
    pub program: Option<FontProgram>,
    paint: TextPaint,
    turn: Rotation,
    /// What its font is called when it is a standard one.
    standard_font: Option<String>,
}

impl TextModel {
    /// `text` in this look, put where a reader who pressed `point` expects it:
    /// the corner of its box where its line starts, below. With all it takes
    /// to write it ([`crate::insert_painted_text`]).
    ///
    /// `page_object` is the page this was read from.
    pub fn at(
        &self,
        document: &Document,
        page_object: ObjectId,
        point: (f64, f64),
        text: &str,
    ) -> Result<(TextRun, TextPaint), EditError> {
        let (along, across) = reading(self.turn);
        let up = (-across, along);
        let above = BELOW_THE_LINE * self.style.font_size;
        let mut paint = self.paint.clone();
        paint.ctm.e = point.0 + above * up.0;
        paint.ctm.f = point.1 + above * up.1;
        let mut run = TextRun {
            text: text.to_string(),
            ..self.run.clone()
        };
        if paint.standard_font.is_some() {
            (run, paint) = self.with_its_font((run, paint));
        }
        run.bbox = painted_text_bbox(document, page_object, &run, &paint)?;
        Ok((run, paint))
    }

    /// [`Self::at`], bringing its font along when it is one the page can be
    /// given. For a font the file does not have: it is there for what an edit
    /// in the queue does, which may be taken back.
    pub fn with_its_font(
        &self,
        (mut run, mut paint): (TextRun, TextPaint),
    ) -> (TextRun, TextPaint) {
        if let Some(name) = &self.standard_font {
            run.resource_font_name = format!("{OWN_FONT_PREFIX}{name}");
            run.font_kind = FontKind::Standard14;
            paint.standard_font = Some(name.clone());
        }
        (run, paint)
    }
}

/// The text new text at `point` looks like; `None` when there is none near.
/// `turn` is how the reader has the page turned, and `suits` what the caller
/// can tell that the page does not: the next near one is taken when it is false.
pub fn text_model(
    document: &Document,
    page_object: ObjectId,
    page: PageId,
    turn: Rotation,
    point: (f64, f64),
    suits: impl Fn(&TextModel) -> bool,
) -> Result<Option<TextModel>, EditError> {
    let located = read_located_content(document, page_object)?;
    let texts: Vec<(Rect, f64)> = (located.text_runs.iter())
        .map(|run| (run.run.bbox, visible_size(&run.placement)))
        .collect();
    let resources = scope_resources(document, page_object, &[]);
    let found = nearest_first(&texts, point)
        .into_iter()
        .map(|place| &located.text_runs[place])
        .filter(|run| can_be_taken_after(document, &resources, &located, run, turn))
        .map(|found| model_of(document, &resources, page, turn, found))
        .find(suits);
    Ok(found)
}

fn model_of(
    document: &Document,
    resources: &Dictionary,
    page: PageId,
    turn: Rotation,
    found: &LocatedTextRun,
) -> TextModel {
    let name = &found.run.resource_font_name;
    let mut model = TextModel {
        run: TextRun {
            page,
            ..found.run.clone()
        },
        style: located_style(document, resources, found),
        program: None,
        standard_font: None,
        paint: paint_of(found),
        turn,
    };
    let font = font_dictionary(document, resources, name)
        .filter(|font| composite::is_composite(document, font));
    if let Some(font) = font {
        let (style, paint) = (&mut model.style, &mut model.paint);
        let face = composite::in_a_standard_font(document, resources, &font, found, style, paint);
        model.standard_font = Some(face.to_string());
        // Always brought: the page has it under no name that is known.
        paint.standard_font = model.standard_font.clone();
    } else {
        // One that cannot be read is one the page does without too.
        model.program = font_program(document, resources, name).ok().flatten();
        model.standard_font = standard_font(document, resources, name);
    }
    model
}

/// The name of the font `resource_name` stands for, when it is one of those this
/// crate puts in.
fn standard_font(
    document: &Document,
    resources: &Dictionary,
    resource_name: &str,
) -> Option<String> {
    let font = font_dictionary(document, resources, resource_name)?;
    let name = resolved_name(document, &font, b"BaseFont")?;
    (STANDARD_14.contains(&name.as_str()) && is_standard_font(document, &font, &name))
        .then_some(name)
}

/// The places in `texts`, each a box and the height of its lines, of those
/// near `point`: the nearest first, and of two as near the one painted last,
/// which is the one on top.
fn nearest_first(texts: &[(Rect, f64)], point: (f64, f64)) -> Vec<usize> {
    let mut near: Vec<(f64, usize)> = (texts.iter().enumerate())
        .map(|(place, (bbox, _))| (distance(*bbox, point), place))
        .filter(|(distance, place)| *distance <= NEAR_LINES * texts[*place].1)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    near.into_iter().map(|(_, place)| place).collect()
}

fn distance(bbox: Rect, (x, y): (f64, f64)) -> f64 {
    let across = (bbox.x - x).max(x - bbox.x - bbox.width).max(0.0);
    let up = (bbox.y - y).max(y - bbox.y - bbox.height).max(0.0);
    across.hypot(up)
}

/// Whether new text written as `run` is can be read, and is like the text of
/// the page. One in a form is not: its names are the form's.
fn can_be_taken_after(
    document: &Document,
    resources: &Dictionary,
    located: &LocatedContent,
    run: &LocatedTextRun,
    turn: Rotation,
) -> bool {
    let name = &run.run.resource_font_name;
    let text = &run.run.text;
    let can_be_read = || {
        font_dictionary(document, resources, name).is_some_and(|font| {
            if composite::is_composite(document, &font) {
                return composite::is_text(document, &font, text);
            }
            text.chars().any(char::is_alphanumeric) && resolve_font(document, &font, name).is_ok()
        })
    };
    run.form_path.is_empty()
        && !is_fallback_resource(name)
        && allowed(document, resources, located, run).0.is_ok()
        && reads_level(run, turn)
        && is_seen(document, resources, &run.paint_state)
        && can_be_read()
}

/// The way text goes that reads level on a page turned by `turn`.
fn reading(turn: Rotation) -> (f64, f64) {
    match turn {
        Rotation::None => (1.0, 0.0),
        Rotation::Clockwise90 => (0.0, 1.0),
        Rotation::Clockwise180 => (-1.0, 0.0),
        Rotation::Clockwise270 => (0.0, -1.0),
    }
}

/// Whether `run` reads from left to right, letters up, on a page turned by
/// `turn`.
fn reads_level(run: &LocatedTextRun, turn: Rotation) -> bool {
    let placement = &run.placement;
    let placed = placement.text_matrix.then(placement.ctm);
    let (along, across) = reading(turn);
    // As it reads once the page is turned.
    let turned = placed.then(Matrix::new(along, -across, across, along, 0.0, 0.0));
    let forward = turned.a * placement.advance.signum();
    let up = turned.d * placement.font_size.signum();
    forward > 0.0 && turned.b.abs() <= 1e-6 * turned.a.abs() && up > 0.0
}

/// Whether text painted with `paint_state` shows, as far as the opacity it
/// sets tells. One behind a mask shows where the mask was made for.
fn is_seen(document: &Document, resources: &Dictionary, paint_state: &[u8]) -> bool {
    let (fill, stroke) = opacity_of(document, resources, paint_state);
    let shown = match PaintState::read(paint_state).render_mode {
        1 => stroke,
        2 => f64::max(fill, stroke),
        _ => fill,
    };
    shown > UNSEEN
}

/// How much of what is filled and of what is stroked shows; nothing behind a
/// mask.
fn opacity_of(document: &Document, resources: &Dictionary, paint_state: &[u8]) -> (f64, f64) {
    let states = (resources.get(b"ExtGState").ok()).and_then(|all| dictionary_at(document, all));
    let (mut fill, mut stroke, mut is_masked) = (1.0, 1.0, false);
    for operation in tokenize(paint_state).unwrap_or_default() {
        let (Some(Operand::Name(name)), "gs") =
            (operation.operands.first(), operation.operator.as_str())
        else {
            continue;
        };
        let state = states
            .as_ref()
            .and_then(|states| dictionary_at(document, states.get(name.as_bytes()).ok()?));
        let Some(state) = state else { continue };
        let number = |key: &[u8]| {
            let value = match state.get(key).ok()? {
                Object::Reference(id) => document.get_object(*id).ok()?,
                direct => direct,
            };
            value.as_float().ok().map(f64::from)
        };
        fill = number(b"ca").unwrap_or(fill);
        stroke = number(b"CA").unwrap_or(stroke);
        if state.has(b"SMask") {
            is_masked = resolved_name(document, &state, b"SMask").as_deref() != Some("None");
        }
    }
    if is_masked {
        return (0.0, 0.0);
    }
    (fill, stroke)
}

fn unplaced(matrix: Matrix) -> Affine {
    Affine {
        a: matrix.a,
        b: matrix.b,
        c: matrix.c,
        d: matrix.d,
        e: 0.0,
        f: 0.0,
    }
}

/// All `run` is painted with but where. What spreads the words of its own line
/// (`Tw`) and lifts it off that (`Ts`) is not of its look.
fn paint_of(run: &LocatedTextRun) -> TextPaint {
    let mut state = run.paint_state.clone();
    state.extend_from_slice(b"0 Tw 0 Ts");
    TextPaint {
        state,
        font_size: run.placement.font_size,
        text_matrix: unplaced(run.placement.text_matrix),
        ctm: unplaced(run.placement.ctm),
        standard_font: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{document_with_content, helvetica_resources};
    use lopdf::{dictionary, Dictionary, Object, Stream};

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_nearest_box_comes_first_whatever_order_they_are_painted_in() {
        let far = (rect(100.0, 130.0, 50.0, 10.0), 10.0);
        let near = (rect(100.0, 110.0, 50.0, 10.0), 10.0);
        assert_eq!(nearest_first(&[far, near], (120.0, 100.0)), [1, 0]);
        assert_eq!(nearest_first(&[near, far], (120.0, 100.0)), [0, 1]);
    }

    /// From the edge of the box, and not from its middle: a long line is near
    /// all along.
    #[test]
    fn the_distance_is_to_the_edge_of_the_box() {
        let long = (rect(0.0, 112.0, 500.0, 10.0), 10.0);
        let short = (rect(495.0, 80.0, 10.0, 5.0), 10.0);
        assert_eq!(nearest_first(&[short, long], (490.0, 100.0)), [1, 0]);
        // Off a corner, straight to it: 3 across and 4 up.
        let corner = (rect(3.0, 4.0, 10.0, 10.0), 10.0);
        let beside = (rect(-20.0, -5.0, 14.9, 10.0), 10.0);
        assert_eq!(nearest_first(&[beside, corner], (0.0, 0.0)), [1, 0]);
    }

    /// A press 30 below: three lines of the first, five of the second.
    #[test]
    fn how_near_is_near_goes_by_the_lines_of_each_text() {
        let ten = (rect(0.0, 30.0, 50.0, 10.0), 10.0);
        let six = (rect(0.0, 30.0, 50.0, 6.0), 6.0);
        assert_eq!(nearest_first(&[six, ten], (10.0, 0.0)), [1]);
        assert_eq!(
            nearest_first(&[ten], (10.0, -0.1)),
            Vec::<usize>::new(),
            "further than that"
        );
    }

    #[test]
    fn of_two_as_near_the_one_on_top_comes_first() {
        let below = (rect(0.0, 10.0, 50.0, 10.0), 10.0);
        let above = (rect(0.0, -20.0, 50.0, 10.0), 10.0);
        assert_eq!(nearest_first(&[below, above], (10.0, 0.0)), [1, 0]);
        assert_eq!(nearest_first(&[above, below], (10.0, 0.0)), [1, 0]);
        // Pressed inside of both.
        let over = (rect(0.0, 0.0, 50.0, 40.0), 10.0);
        assert_eq!(nearest_first(&[below, over], (10.0, 15.0)), [1, 0]);
    }

    fn resources() -> Dictionary {
        let mut resources = helvetica_resources();
        let fonts = resources.get_mut(b"Font").unwrap().as_dict_mut().unwrap();
        fonts.set(
            "T3",
            dictionary! {
                "Type" => "Font", "Subtype" => "Type3", "FontMatrix" => vec![
                    0.001.into(), 0.into(), 0.into(), 0.001.into(), 0.into(), 0.into()],
                "Encoding" => dictionary! { "Type" => "Encoding",
                    "Differences" => vec![97.into(), "a".into(), "b".into()] },
                "FirstChar" => 97, "LastChar" => 98,
                "Widths" => vec![500.into(), 500.into()],
            },
        );
        fonts.set(
            "VFb1.F1",
            dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
                "Encoding" => "WinAnsiEncoding",
            },
        );
        resources.set(
            "ExtGState",
            dictionary! {
                "Clear" => dictionary! { "ca" => 0 },
                "NoStroke" => dictionary! { "CA" => 0 },
                "Half" => dictionary! { "ca" => Object::Real(0.5), "CA" => Object::Real(0.5) },
                "Width" => dictionary! { "LW" => 2 },
                "Masked" => dictionary! { "SMask" => dictionary! { "S" => "Alpha" } },
                "Unmasked" => dictionary! { "SMask" => "None" },
            },
        );
        resources.set(
            "XObject",
            dictionary! {
                "Fm1" => Stream::new(
                    dictionary! {
                        "Type" => "XObject", "Subtype" => "Form",
                        "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                    },
                    b"BT /F1 12 Tf 100 300 Td (Hello) Tj ET".to_vec(),
                ),
            },
        );
        resources
    }

    fn model_on(content: &[u8], turn: Rotation) -> Option<TextModel> {
        let (document, page) = document_with_content(content, resources());
        text_model(&document, page, PageId(0), turn, (100.0, 295.0), |_| true)
            .expect("a readable page")
    }

    /// The nearest, over another in the page's plain look a little further.
    fn passed_over(nearest: &str) -> bool {
        let content = format!("q {nearest} Q BT /F1 9 Tf 100 312 Td (next) Tj ET");
        let model = model_on(content.as_bytes(), Rotation::None);
        match model.expect("the next one is near too").run.text.as_str() {
            "next" => true,
            "Hello" => false,
            other => panic!("{other}"),
        }
    }

    #[test]
    fn the_look_is_that_of_the_nearest_text() {
        let model = model_on(
            b"BT /F1 9 Tf 100 312 Td (next) Tj ET \
              BT /F1 14 Tf 1 0 0 rg 2 Tc 100 300 Td (Hello) Tj ET",
            Rotation::None,
        )
        .expect("a text");
        assert_eq!(model.run.text, "Hello");
        assert_eq!(model.style.font_size, 14.0);
        assert_eq!(model.style.fill_rgb, [1.0, 0.0, 0.0]);
        assert_eq!(model.style.char_spacing, 2.0);
        assert_eq!(model.run.page, PageId(0));
    }

    /// And with none that does there is none.
    #[test]
    fn one_that_does_not_suit_gives_way_to_the_next_near_one() {
        let content = b"BT /F1 9 Tf 100 312 Td (next) Tj ET BT /F1 14 Tf 100 300 Td (Hello) Tj ET";
        let (document, page) = document_with_content(content, resources());
        let found = |suits: fn(&TextModel) -> bool| {
            let at = (100.0, 295.0);
            text_model(&document, page, PageId(0), Rotation::None, at, suits).unwrap()
        };
        let next = found(|model| model.style.font_size < 10.0).expect("the next one");
        assert_eq!(next.run.text, "next");
        assert_eq!(found(|_| false), None);
    }

    #[test]
    fn a_page_with_nothing_near_has_none() {
        assert_eq!(model_on(b"", Rotation::None), None);
        let far = b"BT /F1 12 Tf 100 400 Td (Hello) Tj ET";
        assert_eq!(model_on(far, Rotation::None), None);
    }

    #[test]
    fn text_nobody_sees_is_passed_over() {
        assert!(!passed_over("BT /F1 12 Tf 100 300 Td (Hello) Tj ET"));
        for mode in [3, 4, 5, 6, 7] {
            assert!(passed_over(&format!(
                "BT {mode} Tr /F1 12 Tf 100 300 Td (Hello) Tj ET"
            )));
        }
        for unseen in ["Clear", "Masked"] {
            assert!(passed_over(&format!(
                "/{unseen} gs BT /F1 12 Tf 100 300 Td (Hello) Tj ET"
            )));
        }
        assert!(passed_over(
            "/NoStroke gs BT 1 Tr /F1 12 Tf 100 300 Td (Hello) Tj ET"
        ));
        assert!(passed_over("BT /F1 12 Tf 100 300 Td (   ) Tj ET"));
        assert!(passed_over("BT /F1 0 Tf 100 300 Td (Hello) Tj ET"));
    }

    #[test]
    fn text_that_can_be_seen_through_is_not() {
        for seen in [
            "/Half gs",
            "/Width gs",
            "/Clear gs /Half gs",
            "/Clear gs /Half gs /Width gs",
            "/Masked gs /Unmasked gs",
            "/NoStroke gs",
        ] {
            assert!(
                !passed_over(&format!("{seen} BT /F1 12 Tf 100 300 Td (Hello) Tj ET")),
                "{seen}"
            );
        }
    }

    #[test]
    fn a_bullet_or_a_rule_of_dashes_is_passed_over() {
        assert!(passed_over("BT /F1 12 Tf 100 300 Td (\\225) Tj ET"));
        assert!(passed_over("BT /F1 12 Tf 100 300 Td (-----) Tj ET"));
        assert!(!passed_over("BT /F1 12 Tf 100 300 Td (Hello) Tj ET"));
    }

    #[test]
    fn text_new_text_cannot_be_written_like_is_passed_over() {
        // Its letters are drawings, or its font is for what another font lacks.
        assert!(passed_over("BT /T3 12 Tf 100 300 Td (ab) Tj ET"));
        assert!(passed_over("BT /VFb1.F1 12 Tf 100 300 Td (Hello) Tj ET"));
        // In a form, whose fonts are not the page's.
        assert!(passed_over("/Fm1 Do"));
    }

    #[test]
    fn text_at_another_angle_than_the_page_is_passed_over() {
        for (matrix, passed) in [
            ("0 1 -1 0", true),
            ("-1 0 0 -1", true),
            ("0.7 0.7 -0.7 0.7", true),
            // Mirrored.
            ("-1 0 0 1", true),
            ("1 0 0 -1", true),
            // Slanted, wide.
            ("1 0 0.2 1", false),
            ("2 0 0 1", false),
        ] {
            let text = format!("BT /F1 12 Tf {matrix} 100 300 Tm (Hello) Tj ET");
            assert_eq!(passed_over(&text), passed, "{matrix}");
        }
        // Turned and turned back.
        assert!(!passed_over(
            "1 0 0 -1 0 600 cm BT /F1 12 Tf 1 0 0 -1 100 300 Tm (Hello) Tj ET"
        ));
        assert!(!passed_over(
            "BT /F1 -12 Tf -1 0 0 -1 100 300 Tm (Hello) Tj ET"
        ));
    }

    /// On a page the reader has turned it is what reads level to them that
    /// counts, and the new text stands on the point pressed as they see it.
    #[test]
    fn on_a_turned_page_the_text_level_to_the_reader_is_the_one() {
        for (turn, matrix, up) in [
            (Rotation::None, "1 0 0 1", (0.0, 1.0)),
            (Rotation::Clockwise90, "0 1 -1 0", (-1.0, 0.0)),
            (Rotation::Clockwise180, "-1 0 0 -1", (0.0, -1.0)),
            (Rotation::Clockwise270, "0 -1 1 0", (1.0, 0.0)),
        ] {
            let content = format!("BT /F1 12 Tf {matrix} 100 300 Tm (Hello) Tj ET");
            for asked in [
                Rotation::None,
                Rotation::Clockwise90,
                Rotation::Clockwise180,
                Rotation::Clockwise270,
            ] {
                let model = model_on(content.as_bytes(), asked);
                assert_eq!(model.is_some(), asked == turn, "{asked:?} {matrix}");
                let Some(model) = model else { continue };
                let (document, page) = document_with_content(content.as_bytes(), resources());
                let (run, paint) = model
                    .at(&document, page, (200.0, 400.0), "new")
                    .expect("measured");
                let pen = (paint.ctm.e, paint.ctm.f);
                assert!((pen.0 - 200.0 - 3.0 * up.0).abs() < 1e-9, "{pen:?}");
                assert!((pen.1 - 400.0 - 3.0 * up.1).abs() < 1e-9, "{pen:?}");
                // The corner pressed is one of its box.
                let bbox = run.bbox;
                let corner = |at: f64, from: f64, long: f64| {
                    (at - from).abs() < 1e-9 || (at - from - long).abs() < 1e-9
                };
                assert!(
                    corner(200.0, bbox.x, bbox.width) && corner(400.0, bbox.y, bbox.height),
                    "{bbox:?}"
                );
            }
        }
    }

    /// Where the page is cut out of its content has nothing to do with it.
    #[test]
    fn a_page_box_that_starts_elsewhere_changes_nothing() {
        let content = b"BT /F1 12 Tf -300 -500 Td (Hello) Tj ET";
        let (mut document, page) = document_with_content(content, resources());
        let sheet = document.get_dictionary_mut(page).unwrap();
        sheet.set(
            "MediaBox",
            vec![(-400).into(), (-600).into(), 0.into(), 0.into()],
        );
        let model = text_model(
            &document,
            page,
            PageId(0),
            Rotation::None,
            (-300.0, -505.0),
            |_| true,
        );
        assert_eq!(model.unwrap().expect("near").run.text, "Hello");
    }

    /// The program is there for a shell to draw the text with.
    #[test]
    fn the_font_comes_with_its_program() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
        let document = Document::load(path).expect("committed fixture loads");
        let page = *document.get_pages().values().next().expect("one page");
        let content = crate::read_page_object_content(&document, page, PageId(0)).unwrap();
        let run = (content.text_runs.iter())
            .find(|run| run.text.starts_with("COMPOSICI"))
            .unwrap();
        let point = (run.bbox.x + 2.0, run.bbox.y + 1.0);
        let model = text_model(&document, page, PageId(0), Rotation::None, point, |_| true)
            .unwrap()
            .expect("pressed on it");
        assert_eq!(model.run, *run);
        assert_eq!(
            model.program,
            crate::text_run_font_program(&document, page, run).unwrap()
        );
        assert!(model.program.is_some());
    }
}
