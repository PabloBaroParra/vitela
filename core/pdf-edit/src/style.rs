//! How a text run looks on the page — its font, size, fill colour and
//! spacing — for a shell that draws its own editor over the run and wants
//! the typed text to look like the text it replaces.
//!
//! Read-only, and built from what the parse already records rather than a
//! second pass over the stream: the size and matrices come from
//! [`crate::parse::TextPlacement`], the colour and spacing from the
//! operators in [`crate::parse::LocatedTextRun::paint_state`], and the font
//! from the resources the run's scope resolved its name against.
//!
//! Every length is in **page space** (points, as the run's box is): a run
//! drawn at `9 Tf` under a `2 0 0 2 cm` reports an 18 pt size, because that
//! is the size a reader sees and the size an overlay has to draw at.

pub(crate) mod colour;

use lopdf::{Dictionary, Document, Object, ObjectId};
use pdf_document::TextRun;

use crate::edit::{locate_run_for_style, scope_resources};
use crate::encoding::fallback::{font_look, Look};
use crate::error::EditError;
use crate::parse::{decode_stream, tokenize, LocatedTextRun, Operand, TextPlacement};

/// The largest font program [`text_run_font_program`] decodes. A real
/// embedded font, even a full CJK one, is far below it; a stream that
/// inflates past it is not a font anybody draws with.
const MAX_FONT_PROGRAM_BYTES: usize = 32 * 1024 * 1024;

/// What a run looks like, in page space.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRunStyle {
    /// The font's `/BaseFont`, raw — subset tag and style suffix included
    /// (`ABCDEF+Vera-Bold`). Empty when the font names none.
    pub base_font: String,
    /// The size a reader sees: `Tf` scaled by how far the text and current
    /// transformation matrices reach across the baseline. A slant leans the
    /// letters and makes them no taller.
    pub font_size: f64,
    /// The fill colour as RGB in `0.0..=1.0`. Gray and CMYK are converted
    /// naively; a colour space this cannot read (a pattern, a separation)
    /// reads as black, the initial fill colour.
    pub fill_rgb: [f64; 3],
    /// Whether [`Self::fill_rgb`] is the colour, and not just black for want
    /// of one that could be read.
    pub fill_known: bool,
    /// `Tc`, in page-space points: the gap added after every glyph.
    pub char_spacing: f64,
    /// `Tz` as a factor: `1.0` is unscaled.
    pub horizontal_scale: f64,
    /// Whether the font is a bold face, by its `/BaseFont` name or its
    /// descriptor (`/Flags` ForceBold, a `/FontWeight` of 600 or more).
    /// Says nothing of a stroked "fake bold" — see [`Self::render_mode`].
    pub bold: bool,
    /// Whether the font is an italic face, by its name or its descriptor
    /// (`/Flags` Italic, a non-zero `/ItalicAngle`).
    pub italic: bool,
    /// `Tr`, the text rendering mode: `0` fills, `2` fills and strokes —
    /// the stroke thickening the glyphs is how producers fake a bold face.
    /// A value outside `0..=7` reads as `0`.
    pub render_mode: u8,
}

/// The kind of program a font embeds, which says what a font loader has to
/// be told it is reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontProgramFormat {
    /// `/FontFile2`: a TrueType program.
    TrueType,
    /// `/FontFile3` with `/Subtype /Type1C` or `/CIDFontType0C`: a bare
    /// CFF table.
    Cff,
    /// `/FontFile3` with `/Subtype /OpenType`: a whole OpenType file.
    OpenType,
    /// `/FontFile`: a Type 1 program, cleartext and encrypted portions
    /// as the PDF stores them.
    Type1,
}

/// A font program embedded in the file, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontProgram {
    pub format: FontProgramFormat,
    pub bytes: Vec<u8>,
}

/// How `run` looks where it is painted on the page `page_object`.
///
/// `run` is matched the way an edit matches it, and — because a run with a
/// retype still pending shows text the file does not hold yet — failing
/// that, by its id and font, which a retype leaves alone. A run that only
/// exists because of a pending insertion is not in the file at all, and is
/// refused with the error the edits use.
pub fn text_run_style(
    document: &Document,
    page_object: ObjectId,
    run: &TextRun,
) -> Result<TextRunStyle, EditError> {
    let located = locate_run_for_style(document, page_object, run)?;
    let resources = scope_resources(document, page_object, &located.form_path);
    Ok(located_style(document, &resources, &located))
}

/// [`text_run_style`] of a run already found, whose names `resources` hold.
pub(crate) fn located_style(
    document: &Document,
    resources: &Dictionary,
    located: &LocatedTextRun,
) -> TextRunStyle {
    let font = font_dictionary(document, resources, &located.run.resource_font_name);
    let base_font = font
        .as_ref()
        .and_then(|font| name_of(document, font, b"BaseFont"))
        .unwrap_or_default();
    let look = font
        .as_ref()
        .map(|font| font_look(document, font))
        .unwrap_or_default();
    let fill = colour::fill_of(document, resources, located);
    style_of(located, base_font, look, fill)
}

/// The program embedded for `run`'s font, or `None` for a font that embeds
/// none — a standard-14 font, or one left to the reader's system — or whose
/// program is in a form this does not read (a Type 3 font).
pub fn text_run_font_program(
    document: &Document,
    page_object: ObjectId,
    run: &TextRun,
) -> Result<Option<FontProgram>, EditError> {
    let located = locate_run_for_style(document, page_object, run)?;
    let resources = scope_resources(document, page_object, &located.form_path);
    font_program(document, &resources, &run.resource_font_name)
}

/// [`text_run_font_program`] of the font `resource_name` names in `resources`.
pub(crate) fn font_program(
    document: &Document,
    resources: &Dictionary,
    resource_name: &str,
) -> Result<Option<FontProgram>, EditError> {
    let Some(font) = font_dictionary(document, resources, resource_name) else {
        return Ok(None);
    };
    let Some(descriptor) = font_descriptor(document, &font) else {
        return Ok(None);
    };
    let entries: [(&[u8], Option<FontProgramFormat>); 3] = [
        (b"FontFile2", Some(FontProgramFormat::TrueType)),
        (b"FontFile", Some(FontProgramFormat::Type1)),
        // Its format is in the stream's own `/Subtype`.
        (b"FontFile3", None),
    ];
    for (key, format) in entries {
        let Ok(Object::Reference(id)) = descriptor.get(key) else {
            continue;
        };
        let Ok(stream) = document.get_object(*id).and_then(Object::as_stream) else {
            continue;
        };
        let format = match format {
            Some(format) => format,
            None => match name_of(document, &stream.dict, b"Subtype").as_deref() {
                Some("Type1C" | "CIDFontType0C") => FontProgramFormat::Cff,
                Some("OpenType") => FontProgramFormat::OpenType,
                _ => continue,
            },
        };
        let decoded = decode_stream(document, stream, *id, MAX_FONT_PROGRAM_BYTES)?;
        return Ok(Some(FontProgram {
            format,
            bytes: decoded.bytes,
        }));
    }
    Ok(None)
}

/// The style a located run was painted with.
fn style_of(
    located: &LocatedTextRun,
    base_font: String,
    look: Look,
    fill: Option<[f64; 3]>,
) -> TextRunStyle {
    let placement = &located.placement;
    let transform = placement.text_matrix.then(placement.ctm);
    let horizontal = transform.a.hypot(transform.b);
    let paint = PaintState::read(&located.paint_state);
    TextRunStyle {
        base_font,
        font_size: visible_size(placement),
        fill_rgb: fill.unwrap_or_default(),
        fill_known: fill.is_some(),
        char_spacing: paint.char_spacing * paint.horizontal_scale * horizontal,
        horizontal_scale: paint.horizontal_scale,
        bold: look.bold,
        italic: look.italic,
        render_mode: paint.render_mode,
    }
}

/// The size of a run in page space ([`TextRunStyle::font_size`]); zero for
/// one whose matrices leave nothing to see.
pub(crate) fn visible_size(placement: &TextPlacement) -> f64 {
    let transform = placement.text_matrix.then(placement.ctm);
    let across = transform.a.hypot(transform.b);
    if across < 1e-9 {
        return 0.0;
    }
    let area = transform.a * transform.d - transform.b * transform.c;
    placement.font_size.abs() * area.abs() / across
}

/// What a run's `paint_state` operators set.
pub(crate) struct PaintState {
    pub(crate) char_spacing: f64,
    pub(crate) word_spacing: f64,
    pub(crate) horizontal_scale: f64,
    pub(crate) rise: f64,
    pub(crate) render_mode: u8,
}

impl PaintState {
    /// Reads the operators back, the colours aside ([`colour`]). They are
    /// this crate's own output, so a tokenizer failure can only mean an empty
    /// or unusual state, which reads as the initial one.
    pub(crate) fn read(paint_state: &[u8]) -> Self {
        let mut state = PaintState {
            char_spacing: 0.0,
            word_spacing: 0.0,
            horizontal_scale: 1.0,
            rise: 0.0,
            render_mode: 0,
        };
        let Ok(operations) = tokenize(paint_state) else {
            return state;
        };
        for operation in operations {
            let numbers: Vec<f64> = operation
                .operands
                .iter()
                .filter_map(Operand::as_f64)
                .collect();
            match operation.operator.as_str() {
                "Tc" => state.char_spacing = numbers.first().copied().unwrap_or(0.0),
                "Tw" => state.word_spacing = numbers.first().copied().unwrap_or(0.0),
                "Tz" => state.horizontal_scale = numbers.first().copied().unwrap_or(100.0) / 100.0,
                "Ts" => state.rise = numbers.first().copied().unwrap_or(0.0),
                "Tr" => {
                    state.render_mode = numbers
                        .first()
                        .filter(|mode| (0.0..=7.0).contains(*mode) && mode.fract() == 0.0)
                        .map_or(0, |mode| *mode as u8)
                }
                _ => {}
            }
        }
        state
    }
}

/// The font dictionary `resource_name` names in `resources`.
pub(crate) fn font_dictionary(
    document: &Document,
    resources: &Dictionary,
    resource_name: &str,
) -> Option<Dictionary> {
    let fonts = dictionary_at(document, resources.get(b"Font").ok()?)?;
    dictionary_at(document, fonts.get(resource_name.as_bytes()).ok()?)
}

/// A font's descriptor: its own, or its first descendant's for a composite
/// font, which is where a Type0 font keeps its program.
pub(crate) fn font_descriptor(document: &Document, font: &Dictionary) -> Option<Dictionary> {
    if let Some(descriptor) = font
        .get(b"FontDescriptor")
        .ok()
        .and_then(|object| dictionary_at(document, object))
    {
        return Some(descriptor);
    }
    dictionary_at(
        document,
        descendant_font(document, font)?
            .get(b"FontDescriptor")
            .ok()?,
    )
}

/// The font a composite one is made of.
pub(crate) fn descendant_font(document: &Document, font: &Dictionary) -> Option<Dictionary> {
    let descendants = match font.get(b"DescendantFonts").ok()? {
        Object::Reference(id) => document.get_object(*id).ok()?.as_array().ok()?,
        Object::Array(items) => items,
        _ => return None,
    };
    dictionary_at(document, descendants.first()?)
}

pub(crate) fn dictionary_at(document: &Document, object: &Object) -> Option<Dictionary> {
    match object {
        Object::Dictionary(dict) => Some(dict.clone()),
        Object::Reference(id) => document.get_dictionary(*id).ok().cloned(),
        _ => None,
    }
}

pub(crate) fn name_of(document: &Document, dictionary: &Dictionary, key: &[u8]) -> Option<String> {
    let object = match dictionary.get(key).ok()? {
        Object::Reference(id) => document.get_object(*id).ok()?,
        direct => direct,
    };
    object
        .as_name()
        .ok()
        .map(|name| String::from_utf8_lossy(name).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{document_with_content, helvetica_resources};
    use crate::parse::read_page_object_content;
    use lopdf::dictionary;
    use pdf_document::PageId;

    fn first_run(document: &Document, page: ObjectId) -> TextRun {
        read_page_object_content(document, page, PageId(0))
            .expect("the page parses")
            .text_runs
            .remove(0)
    }

    fn style(content: &[u8]) -> TextRunStyle {
        let (document, page) = document_with_content(content, helvetica_resources());
        let run = first_run(&document, page);
        text_run_style(&document, page, &run).expect("the run has a style")
    }

    fn close(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-6
    }

    /// The committed reportlab quote: its spec paragraph is Vera 9 in a
    /// dark blue with 0.3 pt of character spacing, from an embedded subset.
    fn quote_spec_run() -> (Document, ObjectId, TextRun) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
        let document = Document::load(path).expect("committed fixture loads");
        let page = *document.get_pages().values().next().expect("one page");
        let run = read_page_object_content(&document, page, PageId(0))
            .expect("the page parses")
            .text_runs
            .into_iter()
            .find(|run| run.text.starts_with("COMPOSICI"))
            .expect("the spec paragraph's first line");
        (document, page, run)
    }

    #[test]
    fn the_quote_paragraph_reads_its_size_colour_and_spacing() {
        let (document, page, run) = quote_spec_run();

        let style = text_run_style(&document, page, &run).expect("a style");

        assert!(style.base_font.contains('+'), "{:?}", style.base_font);
        assert!(close(style.font_size, 9.0), "{}", style.font_size);
        let [r, g, b] = style.fill_rgb;
        assert!(
            close(r, 0.1) && close(g, 0.2) && close(b, 0.55),
            "{r} {g} {b}"
        );
        assert!(close(style.char_spacing, 0.3), "{}", style.char_spacing);
        assert!(close(style.horizontal_scale, 1.0));
    }

    #[test]
    fn the_quote_paragraph_embeds_a_truetype_program() {
        let (document, page, run) = quote_spec_run();

        let program = text_run_font_program(&document, page, &run)
            .expect("the read succeeds")
            .expect("the subset is embedded");

        assert_eq!(program.format, FontProgramFormat::TrueType);
        // An sfnt version: 1.0 for TrueType outlines.
        assert_eq!(&program.bytes[..4], &[0, 1, 0, 0]);
    }

    #[test]
    fn a_standard_14_run_has_no_program_and_paints_black() {
        let (document, page) = document_with_content(
            b"BT /F1 24 Tf 100 700 Td (Hello) Tj ET",
            helvetica_resources(),
        );
        let run = first_run(&document, page);

        let style = text_run_style(&document, page, &run).expect("a style");
        let program = text_run_font_program(&document, page, &run).expect("the read succeeds");

        assert_eq!(style.base_font, "Helvetica");
        assert!(close(style.font_size, 24.0));
        assert_eq!(style.fill_rgb, [0.0; 3]);
        assert_eq!(program, None);
    }

    #[test]
    fn gray_and_cmyk_fills_convert_to_rgb() {
        let gray = style(b"0.5 g BT /F1 12 Tf 100 700 Td (Hi) Tj ET");
        assert_eq!(gray.fill_rgb, [0.5; 3]);

        let cmyk = style(b"0 1 1 0 k BT /F1 12 Tf 100 700 Td (Hi) Tj ET");
        assert_eq!(cmyk.fill_rgb, [1.0, 0.0, 0.0]);

        let spaced = style(b"/DeviceRGB cs 0 0.5 1 sc BT /F1 12 Tf 100 700 Td (Hi) Tj ET");
        assert_eq!(spaced.fill_rgb, [0.0, 0.5, 1.0]);
    }

    #[test]
    fn a_colour_in_a_space_this_cannot_read_is_black_and_says_so() {
        let unread = style(b"/P0 cs /Pat sc BT /F1 12 Tf 100 700 Td (Hi) Tj ET");
        assert_eq!(unread.fill_rgb, [0.0; 3]);
        assert!(!unread.fill_known);
        assert!(style(PLAIN).fill_known, "never set is black");
    }

    /// A slant is no size: a synthesized italic reads as it did upright.
    #[test]
    fn a_slanted_run_is_as_big_as_it_was_upright() {
        let slanted = style(b"BT /F1 12 Tf 1 0 0.2126 1 100 700 Tm (Hi) Tj ET");
        assert!(close(slanted.font_size, 12.0), "{}", slanted.font_size);
        let turned = style(b"BT /F1 12 Tf 0 2 -2 0 100 700 Tm (Hi) Tj ET");
        assert!(close(turned.font_size, 24.0), "{}", turned.font_size);
    }

    /// Sizes and spacing are what the page shows: scaled by the matrices.
    #[test]
    fn size_and_spacing_are_in_page_space() {
        let style = style(b"2 0 0 2 0 0 cm BT /F1 12 Tf 1 Tc 50 Tz 10 300 Td (Hi) Tj ET");

        assert!(close(style.font_size, 24.0), "{}", style.font_size);
        assert!(close(style.horizontal_scale, 0.5));
        // 1 unit of Tc, squeezed by Tz to 0.5, doubled by the CTM.
        assert!(close(style.char_spacing, 1.0), "{}", style.char_spacing);
    }

    /// A resources dictionary whose `/F1` is called `base_font` and carries
    /// `descriptor`, if any — the font is not embedded, which the style
    /// read does not need.
    fn font_resources(base_font: &str, descriptor: Option<Dictionary>) -> Dictionary {
        let mut font = dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => Object::Name(base_font.as_bytes().to_vec()),
            "Encoding" => "WinAnsiEncoding",
        };
        if let Some(descriptor) = descriptor {
            font.set("FontDescriptor", descriptor);
        }
        dictionary! { "Font" => dictionary! { "F1" => font } }
    }

    fn style_in(base_font: &str, descriptor: Option<Dictionary>, content: &[u8]) -> TextRunStyle {
        let (document, page) =
            document_with_content(content, font_resources(base_font, descriptor));
        let run = first_run(&document, page);
        text_run_style(&document, page, &run).expect("the run has a style")
    }

    const PLAIN: &[u8] = b"BT /F1 12 Tf 100 700 Td (Hi) Tj ET";

    #[test]
    fn the_font_name_says_bold_and_italic() {
        let regular = style(PLAIN);
        assert!(!regular.bold && !regular.italic);

        let bold = style_in("ABCDEF+Arial-BoldMT", None, PLAIN);
        assert!(bold.bold && !bold.italic);

        let italic = style_in("ABCDEF+Arial-ItalicMT", None, PLAIN);
        assert!(!italic.bold && italic.italic);
    }

    /// A subset named after neither — `ABCDEF+F1` is common — still says
    /// what it is through its descriptor.
    #[test]
    fn the_descriptor_says_bold_and_italic_when_the_name_does_not() {
        let force_bold = style_in(
            "ABCDEF+F1",
            Some(dictionary! { "Flags" => 1i64 << 18 }),
            PLAIN,
        );
        assert!(force_bold.bold && !force_bold.italic);

        let heavy = style_in(
            "ABCDEF+F1",
            Some(dictionary! { "Flags" => 32, "FontWeight" => 700 }),
            PLAIN,
        );
        assert!(heavy.bold);

        let slanted = style_in(
            "ABCDEF+F1",
            Some(dictionary! { "Flags" => 32, "ItalicAngle" => -12 }),
            PLAIN,
        );
        assert!(slanted.italic && !slanted.bold);
    }

    /// `Tr 2` — fill then stroke — is how producers fake a bold face.
    #[test]
    fn the_text_render_mode_is_read() {
        assert_eq!(style(PLAIN).render_mode, 0);
        let faked = style(b"BT /F1 12 Tf 2 Tr 100 700 Td (Hi) Tj ET");
        assert_eq!(faked.render_mode, 2);
        assert!(!faked.bold, "the font itself is not bold");
    }

    /// A run whose retype is still pending shows text the file does not
    /// hold; it is found by its id and font instead.
    #[test]
    fn a_run_with_pending_text_is_found_by_id_and_font() {
        let (document, page) = document_with_content(
            b"1 0 0 rg BT /F1 12 Tf 100 700 Td (Hello) Tj ET",
            helvetica_resources(),
        );
        let mut run = first_run(&document, page);
        run.text = "Retyped".to_string();

        let style = text_run_style(&document, page, &run).expect("a style");

        assert_eq!(style.fill_rgb, [1.0, 0.0, 0.0]);
    }
}
