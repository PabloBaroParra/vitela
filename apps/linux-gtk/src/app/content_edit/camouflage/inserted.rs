//! The look of the box a new text is typed in, when there is text near it for
//! the new one to look like (#974).

use std::cell::OnceCell;

use gtk::{gdk, pango, prelude::*};
use pdf_document::{Rect, TextPaint};
use pdf_edit::{Alignment, TextModel};
use pdf_render::{place_point, point_to_pdf, PagePlacement, PageRotation};

use super::{background, fonts, EditorLook, BOX_ASCENT};
use crate::app::state::PageSlot;

/// How wide the box is with nothing in it, in letters as wide as they are tall.
const EMPTY_WIDTH: f64 = 3.0;

/// How far apart ink and paper have to be in one of red, green and blue.
const TOO_CLOSE: f64 = 0.15;

/// `page` as the reader has it, with no turn of its own: what is placed on it
/// stands upright on the screen, as text like that of a [`TextModel`] does.
pub(crate) fn as_read(page: PagePlacement) -> PagePlacement {
    PagePlacement {
        rotation: PageRotation::None,
        ..page
    }
}

fn empty_box(size_pt: f64) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width: EMPTY_WIDTH * size_pt,
        height: size_pt,
    }
}

/// `point` of `page`, in page space, on the page [`as_read`].
pub(crate) fn point_as_read(point: (f64, f64), page: PagePlacement) -> (f64, f64) {
    let (left, top) = place_point(point, page);
    let (x, y) = point_to_pdf(left, top, as_read(page));
    (f64::from(x), f64::from(y))
}

/// What a page has behind a box, wherever that is on it. The picture of the
/// page is copied when it is first asked, and once.
pub(crate) struct Backdrop {
    texture: Option<gdk::Texture>,
    pixels: OnceCell<Option<background::Pixels>>,
    page: PagePlacement,
}

impl Backdrop {
    pub(crate) fn of(page: &PageSlot) -> Self {
        let shown = page.picture.paintable();
        Self {
            texture: shown.and_then(|paintable| paintable.downcast::<gdk::Texture>().ok()),
            pixels: OnceCell::new(),
            page: page.placement(),
        }
    }

    /// The colour under `block`, on the page [`as_read`].
    fn colour(&self, block: Rect) -> [f64; 3] {
        let copy = || self.texture.as_ref().and_then(background::Pixels::of);
        (self.pixels.get_or_init(copy).as_ref())
            .and_then(|pixels| pixels.sample(block, as_read(self.page)))
            .unwrap_or(background::PAPER)
    }

    /// Whether text like `model` can be read at `point` of the page: not in the
    /// colour the page has there, as far as its own is known. What is only
    /// outlined is not in the colour told.
    pub(crate) fn shows(&self, model: &TextModel, point: (f64, f64)) -> bool {
        const OUTLINED: u8 = 1;
        let style = &model.style;
        if !style.fill_known || style.render_mode == OUTLINED {
            return true;
        }
        let (x, y) = point_as_read(point, self.page);
        let block = Rect {
            x,
            y,
            ..empty_box(style.font_size)
        };
        stands_out(style.fill_rgb, self.colour(block))
    }
}

/// Whether `ink` can be told from `paper`.
fn stands_out(ink: [f64; 3], paper: [f64; 3]) -> bool {
    (ink.iter().zip(paper)).any(|(ink, paper)| (ink - paper).abs() > TOO_CLOSE)
}

/// `ink`, or black or white where that is lost on `paper`.
pub(super) fn told_from(ink: [f64; 3], paper: [f64; 3]) -> [f64; 3] {
    if stands_out(ink, paper) {
        return ink;
    }
    let [r, g, b] = paper;
    let is_light = 0.299 * r + 0.587 * g + 0.114 * b > 0.5;
    [if is_light { 0.0 } else { 1.0 }; 3]
}

/// Where the line of the text in `bbox` starts, below, for a reader who sees
/// it upright on a page turned by `rotation`.
pub(crate) fn lower_corner(bbox: Rect, rotation: PageRotation) -> (f64, f64) {
    let (right, top) = (bbox.x + bbox.width, bbox.y + bbox.height);
    match rotation {
        PageRotation::None => (bbox.x, bbox.y),
        PageRotation::Clockwise90 => (right, bbox.y),
        PageRotation::Clockwise180 => (right, top),
        PageRotation::Clockwise270 => (bbox.x, top),
    }
}

/// Whether text painted with `paint` reads level on a page turned by
/// `rotation`. A page can have been turned since it was typed.
pub(crate) fn reads_level(paint: &TextPaint, rotation: PageRotation) -> bool {
    let (text, page) = (paint.text_matrix, paint.ctm);
    let along = text.a * page.a + text.b * page.c;
    let up = text.a * page.b + text.b * page.d;
    let (forward, aside) = match rotation {
        PageRotation::None => (along, up),
        PageRotation::Clockwise90 => (up, along),
        PageRotation::Clockwise180 => (-along, up),
        PageRotation::Clockwise270 => (-up, along),
    };
    forward > 0.0 && aside.abs() <= 1e-6 * forward
}

impl EditorLook {
    /// The same with its block as the reader sees it on a page turned by
    /// `rotation`: across, whichever way it goes on the page.
    pub(crate) fn upright(mut self, rotation: PageRotation) -> Self {
        if matches!(
            rotation,
            PageRotation::Clockwise90 | PageRotation::Clockwise270
        ) {
            std::mem::swap(&mut self.block.width, &mut self.block.height);
        }
        self
    }

    /// How new text like `model` looks, typed at `point` of `page`, in
    /// page space: a place on the page [`as_read`].
    pub(crate) fn like(
        model: &TextModel,
        page: &Backdrop,
        point: (f64, f64),
        font_map: &pango::FontMap,
    ) -> Self {
        let style = &model.style;
        let program = model.program.as_ref();
        let family = program.and_then(|program| fonts::register(font_map, program));
        let hints = fonts::FaceHints {
            bold: style.bold,
            italic: style.italic,
            render_mode: style.render_mode,
        };
        let mut look = Self {
            font: fonts::choose(&style.base_font, family, hints),
            size_pt: style.font_size,
            colour: style.fill_rgb,
            letter_spacing_pt: style.char_spacing,
            leading_pt: None,
            alignment: Alignment::Left,
            background: background::PAPER,
            block: empty_box(style.font_size),
            first_baseline: 0.0,
            outlined: true,
        }
        .moved_to(point, page.page);
        look.background = page.colour(look.block);
        look
    }

    /// What the page has behind this look with its box at `point`.
    pub(crate) fn background_at(&self, page: &PageSlot, point: (f64, f64)) -> [f64; 3] {
        let there = self.clone().moved_to(point, page.placement());
        Backdrop::of(page).colour(there.block)
    }

    /// The look of [`Self::like`] with its box at `point` of `page`, in page
    /// space: the corner where its line starts, below.
    pub(crate) fn moved_to(mut self, point: (f64, f64), page: PagePlacement) -> Self {
        (self.block.x, self.block.y) = point_as_read(point, page);
        self.first_baseline = self.block.y + (1.0 - BOX_ASCENT) * self.size_pt;
        self
    }
}
