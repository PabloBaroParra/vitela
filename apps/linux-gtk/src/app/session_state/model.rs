//! What is remembered, as values: the window's size, the side panels, the
//! drawing tools' presets, the recently applied annotation colours, the
//! measurement unit, and where each document was being read. Pure — no widgets, no files, no
//! clock — so reading a damaged file and clamping a stale position are
//! tested as text in, values out.
//!
//! ## The file
//!
//! Plain text, one record a line, fields separated by tabs — the shape of
//! `home::hidden_recents`, for the same reasons: it can be read with `cat`,
//! and a line that does not parse costs that line and nothing else. Each
//! `⇥` below is one tab character.
//!
//! ```text
//! vitela-session-state ⇥ 1
//! window ⇥ 1280 ⇥ 900 ⇥ 0
//! panels ⇥ 1 ⇥ 0 ⇥ 360
//! drawing ⇥ ink ⇥ 4 ⇥ 50 ⇥ dashed ⇥ smooth
//! drawing ⇥ shape ⇥ 1 ⇥ 100 ⇥ solid
//! recent-color ⇥ #FF8800
//! recent-color ⇥ #0000FF
//! measure-unit ⇥ in
//! document ⇥ 1795823029 ⇥ 4 ⇥ 0.2500 ⇥ fit-width ⇥ file:///home/user/report.pdf
//! ```
//!
//! The first line names the file and the version of its format. Reading
//! does not check it: every record is a line that stands on its own, and
//! the rules below already skip whatever a reader does not understand, so a
//! file from another version — or one with no header at all — is read for
//! the lines that make sense. A change that would make an old line mean
//! something else must use a new record kind rather than rely on the
//! version.
//!
//! * `window` — width, height, maximized.
//! * `panels` — pages column open, tools column open, tools column width.
//!   A width that was never measured is written as `0`, which no real width
//!   is, and reads back as unmeasured.
//! * `drawing` — one line per drawing tool (`ink`, `shape`): its stroke
//!   width in points, its opacity in percent, and its line style (`solid`,
//!   `dashed` or `dotted`). A tool still on the default preset has no
//!   line. Added after the first files were written, as a
//!   new record kind: a file without these lines reads as the defaults, and
//!   an older reader skips them. A width or opacity the toolbar does not
//!   offer is brought to the nearest one it does, a value that is not a
//!   number is the default, and a line style not known here is `solid`; a
//!   line naming no drawing tool is skipped.
//!
//!   Ink's line may carry a fifth value, `smooth`, when "Smooth strokes"
//!   (issue #843) is on. It is written only then, so an ink preset with
//!   smoothing off is the same line the first `drawing` readers wrote and
//!   read; a line without it, or with anything else there, reads as
//!   smoothing off, and a rectangle's line ignores it. (A reader from before
//!   it existed skips an ink line that has it, and starts ink on the
//!   defaults — the one cost of turning smoothing on.)
//! * `recent-color` — one line per colour last applied through Restyle
//!   (issue #845), newest first, as `#RRGGBB` (either case reads). None is
//!   written while the list is empty, so a file is byte for byte what it was
//!   before the list was remembered until a colour is applied. A new record
//!   kind, so an older reader skips it. A line that is not one `#RRGGBB`
//!   value is skipped, a colour already read is not read again, and only the
//!   first [`RecentColors::MAX`] are kept.
//! * `measure-unit` — the unit lengths are shown in (issue #853): `cm`,
//!   `in` or `pt`. Millimetres, the default, write no line, so a file is
//!   what it was before units could be chosen. A new record kind, so an
//!   older reader skips it; a unit not known here is millimetres. Only what
//!   is shown changes: no remembered length is stored in this unit.
//! * `document` — when it was last seen (Unix seconds), the page index, how
//!   far down that page, the zoom (`fit-width`, `fit-page` or a factor), and
//!   the file as a URI, which escapes the tabs and newlines a path may hold.
//!
//! Reading never fails. A line that is unknown, malformed or out of range is
//! skipped, so a file from a newer version, a truncated one and one that is
//! not this file at all each read as "whatever of it made sense", down to
//! [`State::default`].

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gtk::gio;
use gtk::prelude::FileExt;

use std::num::NonZeroU8;

use pdf_document::annotation::{DashPattern, Opacity};

use crate::app::annotations::recent_colors::{color_hex, parse_color_hex};
use crate::app::annotations::RecentColors;
use crate::app::layout::Zoom;
use crate::app::measure_unit::MeasureUnit;
use crate::app::page_stack::ReadingPosition;
use crate::app::state::{DrawingStyle, DrawingStyles, Tool};

/// The first line of the file: its name and format version. Written, not
/// checked on reading — see the module documentation.
const HEADER: &str = "vitela-session-state\t1";

/// How many documents are remembered. Past this the ones seen longest ago
/// are dropped: the file is read at every start and must stay small.
pub(crate) const MAX_DOCUMENTS: usize = 64;

/// The window sizes worth restoring. Outside these the saved value is a
/// mistake — a file edited by hand, a display that is gone — and the
/// default size is the better answer.
const WINDOW_WIDTH: std::ops::RangeInclusive<i32> = 480..=16_384;
const WINDOW_HEIGHT: std::ops::RangeInclusive<i32> = 360..=16_384;
/// The tools column widths worth restoring.
const PANEL_WIDTH: std::ops::RangeInclusive<i32> = 1..=4_096;
/// The zoom factors the toolbar's ladder reaches (`step_zoom`).
const ZOOM_FACTOR: std::ops::RangeInclusive<f64> = 0.10..=8.0;

/// The window's size while it is not maximized, and whether it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowGeometry {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) maximized: bool,
}

/// The two side columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Panels {
    pub(crate) pages_open: bool,
    pub(crate) tools_open: bool,
    /// The tools column's width while open, or `None` when it was never
    /// measured — the default width then stands.
    pub(crate) tools_width: Option<i32>,
}

/// Where one document was being read.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DocumentView {
    pub(crate) zoom: Zoom,
    pub(crate) reading: ReadingPosition,
    /// When it was recorded, in Unix seconds: what orders the list, and so
    /// which documents are dropped past [`MAX_DOCUMENTS`]. Not what settles
    /// which of two windows' records of one document is kept — a wall
    /// clock can go back (see [`State::merge_documents`]).
    pub(crate) seen: i64,
}

/// Everything remembered between runs.
#[derive(Clone, Default)]
pub(crate) struct State {
    pub(crate) window: Option<WindowGeometry>,
    pub(crate) panels: Option<Panels>,
    /// Ink's and rectangles' width, opacity and line style.
    pub(crate) drawing: DrawingStyles,
    /// The colours last applied through Restyle, newest first.
    pub(crate) recent_colors: RecentColors,
    /// The unit lengths are shown in.
    pub(crate) unit: MeasureUnit,
    /// Most recently seen first, at most [`MAX_DOCUMENTS`].
    documents: Vec<(PathBuf, DocumentView)>,
    /// The documents this process recorded itself
    /// ([`State::remember_document`]) since its last successful write, and
    /// still holds in `documents`, each with the [`RecordMark`] it was
    /// recorded under. Not written: it is what a merge with the file is
    /// decided by.
    recorded: HashMap<PathBuf, u64>,
    /// How many records this process has made: the mark the next one gets.
    records: u64,
}

/// How far this process's records had got when a state was handed to a
/// write: [`State::record_mark`]. Once that write has succeeded,
/// [`State::mark_written`] lets go of every record up to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordMark(u64);

/// Equal when they would write the same file: which records this process
/// made is not part of it.
impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.window == other.window
            && self.panels == other.panels
            && self.drawing == other.drawing
            && self.recent_colors == other.recent_colors
            && self.unit == other.unit
            && self.documents == other.documents
    }
}

fn flag(text: &str) -> Option<bool> {
    match text {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn zoom_text(zoom: Zoom) -> String {
    match zoom {
        Zoom::FitWidth => "fit-width".to_owned(),
        Zoom::FitPage => "fit-page".to_owned(),
        Zoom::Custom(factor) => format!("{factor:.4}"),
    }
}

fn parse_zoom(text: &str) -> Option<Zoom> {
    match text {
        "fit-width" => Some(Zoom::FitWidth),
        "fit-page" => Some(Zoom::FitPage),
        factor => factor
            .parse::<f64>()
            .ok()
            .filter(|factor| ZOOM_FACTOR.contains(factor))
            .map(Zoom::Custom),
    }
}

fn parse_window(fields: &[&str]) -> Option<WindowGeometry> {
    let [width, height, maximized] = fields else {
        return None;
    };
    Some(WindowGeometry {
        width: width
            .parse()
            .ok()
            .filter(|width| WINDOW_WIDTH.contains(width))?,
        height: height
            .parse()
            .ok()
            .filter(|height| WINDOW_HEIGHT.contains(height))?,
        maximized: flag(maximized)?,
    })
}

fn parse_panels(fields: &[&str]) -> Option<Panels> {
    let [pages_open, tools_open, tools_width] = fields else {
        return None;
    };
    Some(Panels {
        pages_open: flag(pages_open)?,
        tools_open: flag(tools_open)?,
        // An unusable width is not a reason to forget which columns were
        // open.
        tools_width: tools_width
            .parse()
            .ok()
            .filter(|width| PANEL_WIDTH.contains(width)),
    })
}

/// The drawing tools with a preset, by the name each has in the file.
const DRAWING_TOOLS: [(&str, Tool); 2] = [("ink", Tool::Ink), ("shape", Tool::Shape)];

fn dash_text(dash: DashPattern) -> &'static str {
    match dash {
        DashPattern::Solid => "solid",
        DashPattern::Dashed => "dashed",
        DashPattern::Dotted => "dotted",
    }
}

/// The preset in `presets` nearest to `text`, the lower one on a tie; `None`
/// when `text` is not a number.
fn nearest_preset(text: &str, presets: &[u8]) -> Option<u8> {
    let value = text.parse::<f64>().ok().filter(|value| value.is_finite())?;
    presets.iter().copied().min_by(|a, b| {
        let distance = |preset: u8| (f64::from(preset) - value).abs();
        distance(*a).total_cmp(&distance(*b))
    })
}

/// Ink's "Smooth strokes" (issue #843), as the line's optional last value.
const SMOOTH: &str = "smooth";

/// One drawing tool's line. Each value that does not parse falls back to
/// that value's default rather than costing the other three.
fn parse_drawing(fields: &[&str]) -> Option<(Tool, DrawingStyle)> {
    let (name, width, opacity, dash, smooth) = match fields {
        [name, width, opacity, dash] => (name, width, opacity, dash, None),
        [name, width, opacity, dash, smooth] => (name, width, opacity, dash, Some(*smooth)),
        _ => return None,
    };
    let (_, tool) = DRAWING_TOOLS.into_iter().find(|(known, _)| known == name)?;
    let default = DrawingStyle::default();
    Some((
        tool,
        DrawingStyle {
            width_pt: nearest_preset(width, &DrawingStyle::WIDTH_PRESETS)
                .and_then(NonZeroU8::new)
                .unwrap_or(default.width_pt),
            opacity: nearest_preset(opacity, &DrawingStyle::OPACITY_PRESETS)
                .and_then(Opacity::from_percent)
                .unwrap_or(default.opacity),
            dash: DashPattern::ALL
                .into_iter()
                .find(|known| dash_text(*known) == *dash)
                .unwrap_or_default(),
            smooth: tool == Tool::Ink && smooth == Some(SMOOTH),
        },
    ))
}

fn parse_document(fields: &[&str]) -> Option<(PathBuf, DocumentView)> {
    let [seen, page_index, fraction, zoom, uri] = fields else {
        return None;
    };
    let fraction: f64 = fraction
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())?;
    let path = gio::File::for_uri(uri).path()?;
    Some((
        path,
        DocumentView {
            zoom: parse_zoom(zoom)?,
            reading: ReadingPosition {
                page_index: page_index.parse().ok()?,
                fraction: fraction.clamp(0.0, 1.0),
            },
            seen: seen.parse().ok()?,
        },
    ))
}

impl State {
    /// Reads a file's text. Never fails: see the module documentation.
    pub(crate) fn parse(text: &str) -> Self {
        let mut state = State::default();
        // Where each path's record is in `state.documents`, so a file of
        // many lines is read in one pass rather than searched at each.
        let mut index = HashMap::new();
        // In file order, which is newest first; settled once all are read.
        let mut recent_colors = Vec::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let kind = fields.next().unwrap_or_default();
            let fields: Vec<&str> = fields.collect();
            match kind {
                "window" => state.window = parse_window(&fields).or(state.window),
                "panels" => state.panels = parse_panels(&fields).or(state.panels),
                "drawing" => {
                    if let Some((tool, style)) = parse_drawing(&fields) {
                        if let Some(preset) = state.drawing.get_mut(tool) {
                            *preset = style;
                        }
                    }
                }
                "recent-color" => {
                    if let [hex] = fields.as_slice() {
                        recent_colors.extend(parse_color_hex(hex));
                    }
                }
                "measure-unit" => {
                    if let [symbol] = fields.as_slice() {
                        state.unit = MeasureUnit::parse(symbol).unwrap_or(state.unit);
                    }
                }
                "document" => {
                    if let Some((path, view)) = parse_document(&fields) {
                        state.keep_newer(&mut index, path, view);
                    }
                }
                _ => {}
            }
        }
        state.recent_colors = RecentColors::from_newest_first(recent_colors);
        state.settle();
        state
    }

    /// The file's text for this state.
    pub(crate) fn serialize(&self) -> String {
        let mut text = format!("{HEADER}\n");
        if let Some(window) = self.window {
            text.push_str(&format!(
                "window\t{}\t{}\t{}\n",
                window.width,
                window.height,
                u8::from(window.maximized)
            ));
        }
        if let Some(panels) = self.panels {
            text.push_str(&format!(
                "panels\t{}\t{}\t{}\n",
                u8::from(panels.pages_open),
                u8::from(panels.tools_open),
                // `0`: never measured. Outside `PANEL_WIDTH`, so it reads
                // back as `None`.
                panels.tools_width.unwrap_or(0)
            ));
        }
        for (name, tool) in DRAWING_TOOLS {
            // A default preset has no line: what a missing one reads as.
            let Some(style) = self
                .drawing
                .get(tool)
                .filter(|style| *style != DrawingStyle::default())
            else {
                continue;
            };
            // Only ink smooths, and only an ink line that does carries the
            // extra value: see the module documentation.
            let smooth = if tool == Tool::Ink && style.smooth {
                format!("\t{SMOOTH}")
            } else {
                String::new()
            };
            text.push_str(&format!(
                "drawing\t{name}\t{}\t{}\t{}{smooth}\n",
                style.width_pt,
                style.opacity.percent(),
                dash_text(style.dash)
            ));
        }
        // An empty list has no line: what a missing one reads as.
        for color in self.recent_colors.colors() {
            text.push_str(&format!("recent-color\t{}\n", color_hex(*color)));
        }
        // Millimetres have no line: what a missing one reads as.
        if self.unit != MeasureUnit::default() {
            text.push_str(&format!("measure-unit\t{}\n", self.unit.symbol()));
        }
        for (path, view) in &self.documents {
            text.push_str(&format!(
                "document\t{}\t{}\t{:.4}\t{}\t{}\n",
                view.seen,
                view.reading.page_index,
                view.reading.fraction,
                zoom_text(view.zoom),
                gio::File::for_path(path).uri()
            ));
        }
        text
    }

    /// Where `path` was last being read, if it is remembered.
    pub(crate) fn document(&self, path: &Path) -> Option<DocumentView> {
        self.documents
            .iter()
            .find(|(known, _)| known == path)
            .map(|(_, view)| *view)
    }

    /// Records `view` for `path` as the most recent. `true` when that
    /// changed what is remembered — the timestamp alone does not count, so
    /// a document left where it was is not a reason to write the file.
    pub(crate) fn remember_document(&mut self, path: &Path, view: DocumentView) -> bool {
        let unchanged = self.documents.first().is_some_and(|(first, known)| {
            first == path && known.zoom == view.zoom && known.reading == view.reading
        });
        if unchanged {
            return false;
        }
        self.documents.retain(|(known, _)| known != path);
        self.documents.insert(0, (path.to_path_buf(), view));
        self.records += 1;
        self.recorded.insert(path.to_path_buf(), self.records);
        self.cut_to_the_limit();
        true
    }

    /// Where this process's records have got to: what to hand
    /// [`State::mark_written`] once a write of this state has succeeded.
    pub(crate) fn record_mark(&self) -> RecordMark {
        RecordMark(self.records)
    }

    /// A write of this state as it was at `mark` succeeded: the records made
    /// up to then are on disk, and from now on no longer outrank the file.
    /// Records made since — while that write was under way — still do.
    pub(crate) fn mark_written(&mut self, mark: RecordMark) {
        self.recorded.retain(|_, recorded| *recorded > mark.0);
    }

    /// Takes in what `other` — the file as it is now — holds for every
    /// document this process has not recorded since its last successful
    /// write: how two windows writing one file keep each other's documents
    /// instead of the last writer erasing the rest.
    ///
    /// Who recorded a record, and when it was last written, decide — not
    /// its timestamp. What this process recorded for a document since its
    /// last successful write, and still holds in its list, wins over the
    /// file: by timestamp it may well be older, after the clock went back
    /// or against a record dated in the future, and the position must go on
    /// updating all the same. Any other document is the file's: one this
    /// process never had, one it only loaded, one whose record it has
    /// already written ([`State::mark_written`]) or one it let fall off its
    /// list — the other window may have read further in each since. The
    /// timestamps still order the list, and so which documents fall off its
    /// end.
    pub(crate) fn merge_documents(&mut self, other: &State) {
        let mut index: HashMap<PathBuf, usize> = self
            .documents
            .iter()
            .enumerate()
            .map(|(position, (path, _))| (path.clone(), position))
            .collect();
        for (path, view) in &other.documents {
            if self.recorded.contains_key(path) {
                continue;
            }
            match index.get(path) {
                Some(&position) => self.documents[position].1 = *view,
                None => {
                    index.insert(path.clone(), self.documents.len());
                    self.documents.push((path.clone(), *view));
                }
            }
        }
        self.settle();
    }

    /// While reading one file: keeps the newer of `view` and the record of
    /// `path` already read, the earlier one on a tie. `index` is where each
    /// path read so far sits in `documents`.
    fn keep_newer(
        &mut self,
        index: &mut HashMap<PathBuf, usize>,
        path: PathBuf,
        view: DocumentView,
    ) {
        match index.get(&path) {
            Some(&position) => {
                let known = &mut self.documents[position].1;
                if view.seen > known.seen {
                    *known = view;
                }
            }
            None => {
                index.insert(path.clone(), self.documents.len());
                self.documents.push((path, view));
            }
        }
    }

    /// Most recent first, and no more than [`MAX_DOCUMENTS`].
    fn settle(&mut self) {
        // Stable, so documents seen in the same second keep their order.
        self.documents
            .sort_by_key(|(_, view)| std::cmp::Reverse(view.seen));
        self.cut_to_the_limit();
    }

    /// Drops the documents past [`MAX_DOCUMENTS`], and with them this
    /// process's claim on them: a document no longer in the list is not
    /// one whose record here outranks the file's.
    fn cut_to_the_limit(&mut self) {
        self.documents.truncate(MAX_DOCUMENTS);
        if !self.recorded.is_empty() {
            let kept: HashSet<&Path> = self
                .documents
                .iter()
                .map(|(path, _)| path.as_path())
                .collect();
            self.recorded
                .retain(|path, _| kept.contains(path.as_path()));
        }
    }

    #[cfg(test)]
    pub(crate) fn document_count(&self) -> usize {
        self.documents.len()
    }

    #[cfg(test)]
    fn recorded_count(&self) -> usize {
        self.recorded.len()
    }
}

/// `reading` as it applies to a document that now has `page_count` pages.
///
/// The file may have been replaced since the position was recorded. A page
/// that is no longer there resolves to the top of the last one that is —
/// the nearest place to where the reader was — rather than to whatever the
/// same fraction happens to be on a different page. `None` for a document
/// with no pages, which has nowhere to be.
pub(crate) fn clamp_reading(
    reading: ReadingPosition,
    page_count: usize,
) -> Option<ReadingPosition> {
    let last = page_count.checked_sub(1)?;
    if reading.page_index > last {
        return Some(ReadingPosition {
            page_index: last,
            fraction: 0.0,
        });
    }
    Some(ReadingPosition {
        page_index: reading.page_index,
        fraction: if reading.fraction.is_finite() {
            reading.fraction.clamp(0.0, 1.0)
        } else {
            0.0
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(page_index: usize, zoom: Zoom, seen: i64) -> DocumentView {
        DocumentView {
            zoom,
            reading: ReadingPosition {
                page_index,
                fraction: 0.25,
            },
            seen,
        }
    }

    fn sample() -> State {
        let mut state = State {
            window: Some(WindowGeometry {
                width: 1280,
                height: 900,
                maximized: true,
            }),
            panels: Some(Panels {
                pages_open: true,
                tools_open: false,
                tools_width: Some(412),
            }),
            ..State::default()
        };
        state.remember_document(Path::new("/home/user/a.pdf"), view(4, Zoom::FitPage, 100));
        state.remember_document(
            Path::new("/home/user/b.pdf"),
            view(0, Zoom::Custom(1.25), 200),
        );
        state
    }

    #[test]
    fn a_state_reads_back_as_it_was_written() {
        let state = sample();

        let read = State::parse(&state.serialize());

        assert!(read == state);
        assert_eq!(read.window, state.window);
        assert_eq!(read.panels, state.panels);
        let a = read.document(Path::new("/home/user/a.pdf")).expect("a.pdf");
        assert!(a.zoom == Zoom::FitPage);
        assert_eq!(a.reading.page_index, 4);
        assert_eq!(a.reading.fraction, 0.25);
        assert_eq!(a.seen, 100);
        let b = read.document(Path::new("/home/user/b.pdf")).expect("b.pdf");
        assert!(b.zoom == Zoom::Custom(1.25));
    }

    #[test]
    fn the_written_file_is_the_documented_text() {
        assert_eq!(
            sample().serialize(),
            "vitela-session-state\t1\n\
             window\t1280\t900\t1\n\
             panels\t1\t0\t412\n\
             document\t200\t0\t0.2500\t1.2500\tfile:///home/user/b.pdf\n\
             document\t100\t4\t0.2500\tfit-page\tfile:///home/user/a.pdf\n"
        );
    }

    /// A path may hold a tab or a newline; the URI escapes both, so the
    /// record stays one line of five fields.
    #[test]
    fn a_path_with_a_tab_a_newline_and_an_accent_survives() {
        let path = Path::new("/home/user/informe\tfinal\nversión 2.pdf");
        let mut state = State::default();
        state.remember_document(path, view(2, Zoom::FitWidth, 5));

        let text = state.serialize();
        assert_eq!(text.lines().count(), 2, "the header and one record");
        let read = State::parse(&text);

        assert_eq!(
            read.document(path)
                .expect("the document")
                .reading
                .page_index,
            2
        );
    }

    #[test]
    fn an_empty_or_missing_file_is_the_defaults() {
        assert!(State::parse("") == State::default());
        assert_eq!(State::default().window, None);
        assert_eq!(State::default().panels, None);
        assert_eq!(State::default().document_count(), 0);
    }

    #[test]
    fn a_file_that_is_not_this_file_is_the_defaults() {
        for text in [
            "%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n",
            "\u{0}\u{1}\u{2}\tbinary\tnoise\n\n\n",
            "{\"window\": {\"width\": 1280}}",
            "window\nwindow\t\npanels\t1\ndocument\t1\t2\n",
        ] {
            assert!(State::parse(text) == State::default(), "{text:?}");
        }
    }

    /// A bad line costs that line: what else the file holds is still read.
    #[test]
    fn a_damaged_line_is_skipped_and_the_rest_is_kept() {
        let text = "vitela-session-state\t1\n\
                    window\twide\t900\t0\n\
                    panels\t0\t1\t300\n\
                    document\tnot-a-time\t0\t0.5\tfit-width\tfile:///home/user/a.pdf\n\
                    document\t50\t3\t0.5\tfit-width\tfile:///home/user/b.pdf\n\
                    something-from-a-newer-version\t1\t2\t3\n";

        let read = State::parse(text);

        assert_eq!(read.window, None);
        assert_eq!(
            read.panels,
            Some(Panels {
                pages_open: false,
                tools_open: true,
                tools_width: Some(300),
            })
        );
        assert_eq!(read.document_count(), 1);
        assert!(read.document(Path::new("/home/user/b.pdf")).is_some());
    }

    /// A file cut short mid-line, as a crash during a write that was not
    /// atomic would leave it.
    #[test]
    fn a_truncated_file_keeps_its_whole_lines() {
        let whole = sample().serialize();
        let cut = &whole[..whole.len() - 30];

        let read = State::parse(cut);

        assert_eq!(read.window, sample().window);
        assert_eq!(read.panels, sample().panels);
        assert_eq!(read.document_count(), 1);
    }

    #[test]
    fn a_window_size_that_cannot_be_right_is_not_restored() {
        for line in [
            "window\t0\t0\t0",
            "window\t-1280\t900\t0",
            "window\t100\t900\t0",
            "window\t1280\t20\t0",
            "window\t999999\t900\t0",
            "window\t1280\t900\tyes",
            "window\t1280\t900",
            "window\t1280\t900\t0\textra",
            "window\t1280.5\t900\t0",
        ] {
            assert_eq!(State::parse(line).window, None, "{line}");
        }
    }

    /// The columns' state is worth keeping even when the width is not.
    #[test]
    fn a_panel_width_that_cannot_be_right_keeps_the_open_flags() {
        for width in ["0", "-40", "99999", "wide"] {
            let read = State::parse(&format!("panels\t0\t0\t{width}"));

            assert_eq!(
                read.panels,
                Some(Panels {
                    pages_open: false,
                    tools_open: false,
                    tools_width: None,
                }),
                "{width}"
            );
        }
    }

    #[test]
    fn a_zoom_outside_the_ladder_or_not_a_number_drops_the_record() {
        for zoom in ["0", "0.01", "64", "NaN", "inf", "-1", "huge", ""] {
            let read = State::parse(&format!(
                "document\t1\t0\t0.5\t{zoom}\tfile:///home/user/a.pdf"
            ));

            assert_eq!(read.document_count(), 0, "{zoom:?}");
        }
    }

    #[test]
    fn a_fraction_is_clamped_and_one_that_is_not_a_number_drops_the_record() {
        let read = State::parse("document\t1\t0\t7.5\tfit-width\tfile:///home/user/a.pdf");
        let kept = read.document(Path::new("/home/user/a.pdf")).expect("kept");
        assert_eq!(kept.reading.fraction, 1.0);

        for fraction in ["NaN", "inf", "half"] {
            let read = State::parse(&format!(
                "document\t1\t0\t{fraction}\tfit-width\tfile:///home/user/a.pdf"
            ));
            assert_eq!(read.document_count(), 0, "{fraction}");
        }
    }

    #[test]
    fn a_record_that_names_no_local_file_is_dropped() {
        for uri in ["https://example.org/a.pdf", "not a uri", ""] {
            let read = State::parse(&format!("document\t1\t0\t0.5\tfit-width\t{uri}"));

            assert_eq!(read.document_count(), 0, "{uri:?}");
        }
    }

    #[test]
    fn the_same_document_twice_keeps_the_newer_record() {
        let text = "document\t10\t1\t0.0\tfit-width\tfile:///home/user/a.pdf\n\
                    document\t30\t3\t0.0\tfit-width\tfile:///home/user/a.pdf\n\
                    document\t20\t2\t0.0\tfit-width\tfile:///home/user/a.pdf\n";

        let read = State::parse(text);

        assert_eq!(read.document_count(), 1);
        let kept = read.document(Path::new("/home/user/a.pdf")).expect("kept");
        assert_eq!((kept.seen, kept.reading.page_index), (30, 3));
    }

    #[test]
    fn remembering_a_document_puts_it_first_and_keeps_one_record_of_it() {
        let mut state = sample();
        let a = Path::new("/home/user/a.pdf");

        assert!(state.remember_document(a, view(9, Zoom::FitWidth, 300)));

        assert_eq!(state.document_count(), 2);
        assert_eq!(state.document(a).expect("a.pdf").reading.page_index, 9);
        assert!(state
            .serialize()
            .lines()
            .nth(3)
            .is_some_and(|line| line.ends_with("a.pdf")));
    }

    /// The timer fires on every scroll that settles; a view that did not
    /// move must not be a reason to write the file again.
    #[test]
    fn remembering_the_same_view_again_changes_nothing() {
        let mut state = sample();
        let b = Path::new("/home/user/b.pdf");

        assert!(!state.remember_document(b, view(0, Zoom::Custom(1.25), 999)));

        assert_eq!(state.document(b).expect("b.pdf").seen, 200);
    }

    #[test]
    fn only_so_many_documents_are_remembered_and_the_oldest_go() {
        let mut state = State::default();
        for index in 0..MAX_DOCUMENTS + 10 {
            let path = PathBuf::from(format!("/home/user/{index}.pdf"));
            state.remember_document(&path, view(0, Zoom::FitWidth, index as i64));
        }

        assert_eq!(state.document_count(), MAX_DOCUMENTS);
        assert!(state.document(Path::new("/home/user/0.pdf")).is_none());
        assert!(state.document(Path::new("/home/user/9.pdf")).is_none());
        assert!(state.document(Path::new("/home/user/10.pdf")).is_some());

        let read = State::parse(&state.serialize());
        assert_eq!(read.document_count(), MAX_DOCUMENTS);
    }

    /// A file holding more than the limit — written by hand, or by a
    /// version with a higher one — is cut down on the way in.
    #[test]
    fn an_overlong_file_is_cut_to_the_limit_keeping_the_newest() {
        let text: String = (0..MAX_DOCUMENTS + 5)
            .map(|index| {
                format!("document\t{index}\t0\t0.0\tfit-width\tfile:///home/user/{index}.pdf\n")
            })
            .collect();

        let read = State::parse(&text);

        assert_eq!(read.document_count(), MAX_DOCUMENTS);
        assert!(read.document(Path::new("/home/user/4.pdf")).is_none());
        assert!(read.document(Path::new("/home/user/5.pdf")).is_some());
    }

    /// Two windows, one file: each takes in what the other wrote, and what
    /// this window recorded since its last write wins for a document both
    /// hold — the clock is not what decides it.
    #[test]
    fn merging_keeps_the_other_window_s_documents_and_this_window_s_unwritten_record() {
        let mut mine = State::default();
        mine.remember_document(
            Path::new("/home/user/shared.pdf"),
            view(1, Zoom::FitWidth, 10),
        );
        mine.remember_document(
            Path::new("/home/user/mine.pdf"),
            view(2, Zoom::FitWidth, 40),
        );
        let mut theirs = State::default();
        theirs.remember_document(
            Path::new("/home/user/shared.pdf"),
            view(7, Zoom::FitPage, 30),
        );
        theirs.remember_document(
            Path::new("/home/user/theirs.pdf"),
            view(3, Zoom::FitWidth, 20),
        );

        mine.merge_documents(&theirs);

        assert_eq!(mine.document_count(), 3);
        let shared = mine
            .document(Path::new("/home/user/shared.pdf"))
            .expect("shared");
        assert_eq!((shared.seen, shared.reading.page_index), (10, 1));
        assert!(mine.document(Path::new("/home/user/theirs.pdf")).is_some());
        let order: Vec<String> = mine
            .serialize()
            .lines()
            .skip(1)
            .map(|line| line.rsplit('/').next().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(order, ["mine.pdf", "theirs.pdf", "shared.pdf"]);
    }

    /// The wall clock went back after the file was written: what this
    /// window records now is older by its timestamp, and is still the
    /// position to keep.
    #[test]
    fn a_position_recorded_after_the_clock_moved_back_still_wins() {
        let a = Path::new("/home/user/a.pdf");
        let file = "document\t1000\t3\t0.0\tfit-width\tfile:///home/user/a.pdf\n";
        let mut mine = State::parse(file);

        mine.remember_document(a, view(8, Zoom::FitPage, 500));
        mine.merge_documents(&State::parse(file));

        let kept = mine.document(a).expect("a.pdf");
        assert_eq!((kept.seen, kept.reading.page_index), (500, 8));
    }

    /// A record dated in the future — a clock that was wrong, a file from
    /// another machine — must not freeze the document's position.
    #[test]
    fn a_future_dated_record_in_the_file_does_not_freeze_the_position() {
        let a = Path::new("/home/user/a.pdf");
        let file = format!(
            "document\t{}\t3\t0.0\tfit-width\tfile:///home/user/a.pdf\n",
            i64::MAX
        );
        let mut mine = State::parse(&file);

        for page_index in [5, 6] {
            mine.remember_document(a, view(page_index, Zoom::FitWidth, 100));
            mine.merge_documents(&State::parse(&file));

            assert_eq!(
                mine.document(a).expect("a.pdf").reading.page_index,
                page_index
            );
        }
    }

    /// What this window only loaded, and never recorded, is the file's:
    /// another window that moved on in it since is not undone.
    #[test]
    fn a_document_only_loaded_takes_the_file_s_newer_record() {
        let a = Path::new("/home/user/a.pdf");
        let mut mine = State::parse("document\t50\t3\t0.0\tfit-width\tfile:///home/user/a.pdf\n");
        mine.remember_document(Path::new("/home/user/b.pdf"), view(1, Zoom::FitWidth, 60));
        // The other window read a.pdf further, with a clock behind this one.
        let theirs = State::parse("document\t40\t9\t0.0\tfit-width\tfile:///home/user/a.pdf\n");

        mine.merge_documents(&theirs);

        assert_eq!(mine.document(a).expect("a.pdf").reading.page_index, 9);
        assert!(mine.document(Path::new("/home/user/b.pdf")).is_some());
    }

    /// The second instance writing must not erase the first instance's
    /// records of documents it never opened, nor take over a record it
    /// did make.
    #[test]
    fn two_instances_writing_in_turn_keep_each_other_s_documents() {
        let path = |name: &str| PathBuf::from(format!("/home/user/{name}.pdf"));
        let mut first = State::default();
        first.remember_document(&path("first"), view(1, Zoom::FitWidth, 10));
        let mut second = State::default();
        second.remember_document(&path("second"), view(2, Zoom::FitWidth, 20));

        // First writes, second writes over it, first writes again.
        let file = first.clone();
        second.merge_documents(&file);
        let file = second.clone();
        first.merge_documents(&file);

        for state in [&first, &second] {
            assert_eq!(state.document_count(), 2);
            assert_eq!(
                state
                    .document(&path("first"))
                    .expect("first")
                    .reading
                    .page_index,
                1
            );
            assert_eq!(
                state
                    .document(&path("second"))
                    .expect("second")
                    .reading
                    .page_index,
                2
            );
        }
    }

    /// A document this window recorded and then let fall off the end of its
    /// list is no longer its own: another window's record of it is kept,
    /// and what this window holds stays as bounded as its list.
    #[test]
    fn a_document_this_window_let_go_of_takes_the_file_s_record() {
        let let_go = Path::new("/home/user/let-go.pdf");
        let mut mine = State::default();
        mine.remember_document(let_go, view(1, Zoom::FitWidth, 1));
        for index in 0..MAX_DOCUMENTS {
            let path = PathBuf::from(format!("/home/user/{index}.pdf"));
            mine.remember_document(&path, view(0, Zoom::FitWidth, 10 + index as i64));
        }
        assert!(mine.document(let_go).is_none(), "it fell off the list");
        let mut theirs = State::default();
        theirs.remember_document(let_go, view(7, Zoom::FitPage, 1_000));

        mine.merge_documents(&theirs);

        assert_eq!(
            mine.document(let_go).map(|view| view.reading.page_index),
            Some(7),
            "the other window's record is kept"
        );
        assert!(
            mine.recorded_count() <= MAX_DOCUMENTS,
            "{} records held for {MAX_DOCUMENTS} documents",
            mine.recorded_count()
        );
    }

    /// One window records a document and writes; another reads further in
    /// it — with a clock behind the first — and writes; the first writes
    /// again over something unrelated. A record made once does not outrank
    /// every later record of the document for as long as the window lives.
    #[test]
    fn a_record_already_written_does_not_outrank_a_later_one_from_the_file() {
        let a = Path::new("/home/user/a.pdf");
        let mut first = State::default();
        first.remember_document(a, view(1, Zoom::FitWidth, 10));
        let written = first.record_mark();
        let mut file = first.clone();
        file.merge_documents(&State::default());
        first.mark_written(written);

        let mut second = State::parse(&file.serialize());
        second.remember_document(a, view(7, Zoom::FitWidth, 5));
        second.merge_documents(&file);
        let file = State::parse(&second.serialize());

        first.remember_document(Path::new("/home/user/b.pdf"), view(2, Zoom::FitWidth, 30));
        first.merge_documents(&file);

        assert_eq!(first.document(a).expect("a.pdf").reading.page_index, 7);
    }

    /// A record made while a write was under way is newer than that write:
    /// it still wins over the file once the write lands.
    #[test]
    fn a_record_made_during_a_write_still_wins_after_it() {
        let a = Path::new("/home/user/a.pdf");
        let mut mine = State::default();
        mine.remember_document(a, view(1, Zoom::FitWidth, 10));
        let handed = mine.record_mark();
        mine.remember_document(a, view(4, Zoom::FitWidth, 11));
        mine.mark_written(handed);

        let theirs = State::parse("document\t9000\t9\t0.0\tfit-width\tfile:///home/user/a.pdf\n");
        mine.merge_documents(&theirs);

        assert_eq!(mine.document(a).expect("a.pdf").reading.page_index, 4);
    }

    /// A hostile file of many records of one path, and of many paths:
    /// read in one pass, with the same answer as before.
    #[test]
    fn a_file_of_many_records_is_read_in_one_pass_with_the_same_result() {
        let mut text = String::new();
        // Each of 20 000 paths twice; the second record of each is newer.
        for index in 0..40_000 {
            text.push_str(&format!(
                "document\t{index}\t{}\t0.0\tfit-width\tfile:///home/user/{}.pdf\n",
                index % 7,
                index % 20_000
            ));
        }
        let started = std::time::Instant::now();

        let read = State::parse(&text);

        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "took {:?}",
            started.elapsed()
        );
        assert_eq!(read.document_count(), MAX_DOCUMENTS);
        let newest = read
            .document(Path::new("/home/user/19999.pdf"))
            .expect("the newest path");
        assert_eq!(
            (newest.seen, newest.reading.page_index),
            (39_999, 39_999 % 7)
        );
        assert!(read.document(Path::new("/home/user/19935.pdf")).is_none());
        assert!(read.document(Path::new("/home/user/19936.pdf")).is_some());
    }

    /// The header names the file and its format; reading does not need it.
    /// An unmeasured tools width is written as `0`, which reads back as
    /// unmeasured.
    #[test]
    fn an_unmeasured_tools_width_round_trips_through_its_zero_sentinel() {
        let state = State {
            panels: Some(Panels {
                pages_open: true,
                tools_open: true,
                tools_width: None,
            }),
            ..State::default()
        };

        let text = state.serialize();

        assert!(text.contains("panels\t1\t1\t0\n"));
        assert_eq!(State::parse(&text).panels, state.panels);
    }

    #[test]
    fn merging_an_older_record_of_a_document_changes_nothing() {
        let mut mine = sample();
        let mut theirs = State::default();
        theirs.remember_document(Path::new("/home/user/b.pdf"), view(8, Zoom::FitPage, 1));

        mine.merge_documents(&theirs);

        assert_eq!(
            mine.document(Path::new("/home/user/b.pdf"))
                .expect("b.pdf")
                .reading
                .page_index,
            0
        );
    }

    fn preset(width: u8, opacity: u8, dash: DashPattern) -> DrawingStyle {
        DrawingStyle {
            width_pt: NonZeroU8::new(width).expect("a width"),
            opacity: Opacity::from_percent(opacity).expect("an opacity"),
            dash,
            smooth: false,
        }
    }

    fn smoothed(style: DrawingStyle) -> DrawingStyle {
        DrawingStyle {
            smooth: true,
            ..style
        }
    }

    /// Issue #843: ink's "Smooth strokes" reads back as it was written, as
    /// a fifth value only ink's line carries.
    #[test]
    fn ink_smoothing_reads_back_as_it_was_written() {
        let state = State {
            drawing: DrawingStyles {
                ink: smoothed(preset(4, 50, DashPattern::Dashed)),
                shape: preset(8, 100, DashPattern::Dotted),
            },
            ..sample()
        };

        let text = state.serialize();
        let read = State::parse(&text);

        assert!(
            text.contains("drawing\tink\t4\t50\tdashed\tsmooth\n"),
            "{text}"
        );
        assert!(text.contains("drawing\tshape\t8\t100\tdotted\n"), "{text}");
        assert_eq!(read.drawing, state.drawing);
        assert!(read == state);
    }

    /// Smoothing alone is a change from the default preset: it gets a line.
    #[test]
    fn smoothing_alone_writes_an_ink_line() {
        let state = State {
            drawing: DrawingStyles {
                ink: smoothed(DrawingStyle::default()),
                ..DrawingStyles::default()
            },
            ..State::default()
        };

        let text = state.serialize();

        assert_eq!(
            text,
            "vitela-session-state\t1\ndrawing\tink\t1\t100\tsolid\tsmooth\n"
        );
        assert_eq!(State::parse(&text).drawing, state.drawing);
    }

    /// A line written before smoothing existed has four values after the
    /// tool: it reads as it always did, with smoothing off.
    #[test]
    fn an_ink_line_without_the_smoothing_value_reads_as_off() {
        let read = State::parse("drawing\tink\t4\t50\tdashed\n");

        assert_eq!(read.drawing.ink, preset(4, 50, DashPattern::Dashed));
    }

    /// Anything but `smooth` in that place is off, and the rest of the line
    /// still counts; a rectangle never smooths, whatever its line says.
    #[test]
    fn a_smoothing_value_that_cannot_be_right_is_off() {
        for value in ["", "1", "true", "SMOOTH", "smooth ", "garbage"] {
            let line = format!("drawing\tink\t4\t50\tdashed\t{value}");

            let read = State::parse(&line);

            assert_eq!(
                read.drawing.ink,
                preset(4, 50, DashPattern::Dashed),
                "{line:?}"
            );
        }
        let read = State::parse("drawing\tshape\t8\t100\tdotted\tsmooth");
        assert_eq!(read.drawing.shape, preset(8, 100, DashPattern::Dotted));
    }

    fn presets() -> DrawingStyles {
        DrawingStyles {
            ink: preset(4, 50, DashPattern::Dashed),
            shape: preset(8, 100, DashPattern::Dotted),
        }
    }

    /// Issue #841: each drawing tool's preset reads back as it was written.
    #[test]
    fn both_drawing_presets_read_back_as_they_were_written() {
        let state = State {
            drawing: presets(),
            ..sample()
        };

        let text = state.serialize();
        let read = State::parse(&text);

        assert!(text.contains("drawing\tink\t4\t50\tdashed\n"), "{text}");
        assert!(text.contains("drawing\tshape\t8\t100\tdotted\n"), "{text}");
        assert_eq!(read.drawing, presets());
        assert!(read == state);
    }

    /// A preset left at the default writes no line, so a file is what it
    /// was before presets were remembered until one is changed.
    #[test]
    fn a_default_drawing_preset_writes_no_line() {
        let state = State {
            drawing: DrawingStyles {
                shape: preset(8, 100, DashPattern::Dotted),
                ..DrawingStyles::default()
            },
            ..State::default()
        };

        let text = state.serialize();

        assert_eq!(
            text,
            "vitela-session-state\t1\ndrawing\tshape\t8\t100\tdotted\n"
        );
        assert_eq!(State::parse(&text).drawing, state.drawing);
    }

    /// A file written before presets were remembered has no `drawing`
    /// lines: both tools start on the defaults, and the rest is read.
    #[test]
    fn a_file_without_drawing_presets_reads_them_as_the_defaults() {
        let text = "vitela-session-state\t1\n\
                    window\t1280\t900\t0\n\
                    panels\t1\t0\t412\n\
                    document\t100\t4\t0.2500\tfit-page\tfile:///home/user/a.pdf\n";

        let read = State::parse(text);

        assert_eq!(read.drawing, DrawingStyles::default());
        assert_eq!(
            read.window,
            sample().window.map(|window| WindowGeometry {
                maximized: false,
                ..window
            })
        );
        assert_eq!(read.panels, sample().panels);
        assert_eq!(read.document_count(), 1);
    }

    /// The presets' lines change nothing about what else the file says.
    #[test]
    fn drawing_presets_do_not_disturb_the_other_records() {
        let mut text = sample().serialize();
        text.push_str("drawing\tink\t4\t50\tdashed\ndrawing\tshape\t8\t100\tdotted\n");

        let read = State::parse(&text);

        assert_eq!(read.window, sample().window);
        assert_eq!(read.panels, sample().panels);
        assert_eq!(read.document_count(), 2);
        assert_eq!(read.drawing, presets());
    }

    /// A value the toolbar never offers is brought to the nearest preset it
    /// does; one that is not a number at all is the default.
    #[test]
    fn a_drawing_value_that_cannot_be_right_is_snapped_or_the_default() {
        for (line, expected) in [
            (
                "drawing\tink\t5\t60\tdashed",
                preset(4, 50, DashPattern::Dashed),
            ),
            (
                "drawing\tink\t200\t0\tsolid",
                preset(12, 10, DashPattern::Solid),
            ),
            (
                "drawing\tink\t-3\t999\tdotted",
                preset(1, 100, DashPattern::Dotted),
            ),
            (
                "drawing\tink\t7.4\t80.1\tsolid",
                preset(8, 75, DashPattern::Solid),
            ),
            (
                "drawing\tink\twide\t50\tdashed",
                preset(1, 50, DashPattern::Dashed),
            ),
            (
                "drawing\tink\tNaN\tinf\tdashed",
                preset(1, 100, DashPattern::Dashed),
            ),
            (
                "drawing\tink\t4\t\tdashed",
                preset(4, 100, DashPattern::Dashed),
            ),
            (
                "drawing\tink\t4\t50\twavy",
                preset(4, 50, DashPattern::Solid),
            ),
            ("drawing\tink\t4\t50\t", preset(4, 50, DashPattern::Solid)),
        ] {
            let read = State::parse(line);

            assert_eq!(read.drawing.ink, expected, "{line:?}");
            assert_eq!(read.drawing.shape, DrawingStyle::default(), "{line:?}");
        }
    }

    /// A line naming no drawing tool, or with the wrong number of fields,
    /// is skipped: the presets stay the defaults.
    #[test]
    fn a_drawing_line_that_does_not_parse_is_skipped() {
        for line in [
            "drawing\thighlight\t4\t50\tdashed",
            "drawing\t\t4\t50\tdashed",
            "drawing\tink\t4\t50",
            "drawing\tink\t4\t50\tdashed\tsmooth\textra",
            "drawing",
        ] {
            assert_eq!(
                State::parse(line).drawing,
                DrawingStyles::default(),
                "{line:?}"
            );
        }
    }

    fn reading(page_index: usize, fraction: f64) -> ReadingPosition {
        ReadingPosition {
            page_index,
            fraction,
        }
    }

    #[test]
    fn a_position_on_a_page_that_is_still_there_is_kept() {
        assert_eq!(clamp_reading(reading(3, 0.4), 10), Some(reading(3, 0.4)));
        assert_eq!(clamp_reading(reading(9, 1.0), 10), Some(reading(9, 1.0)));
    }

    /// The document was replaced by a shorter one: the top of its last
    /// page, not the same fraction of some other page.
    #[test]
    fn a_position_past_the_end_goes_to_the_top_of_the_last_page() {
        assert_eq!(clamp_reading(reading(40, 0.7), 10), Some(reading(9, 0.0)));
        assert_eq!(clamp_reading(reading(10, 0.0), 10), Some(reading(9, 0.0)));
        assert_eq!(clamp_reading(reading(1, 0.5), 1), Some(reading(0, 0.0)));
    }

    #[test]
    fn a_document_with_no_pages_has_no_position() {
        assert_eq!(clamp_reading(reading(0, 0.0), 0), None);
    }

    #[test]
    fn a_fraction_that_is_out_of_range_is_brought_back_into_it() {
        assert_eq!(clamp_reading(reading(2, 4.0), 5), Some(reading(2, 1.0)));
        assert_eq!(clamp_reading(reading(2, -1.0), 5), Some(reading(2, 0.0)));
        assert_eq!(
            clamp_reading(reading(2, f64::NAN), 5),
            Some(reading(2, 0.0))
        );
    }

    fn rgb(r: u8, g: u8, b: u8) -> pdf_document::Color {
        pdf_document::Color { r, g, b }
    }

    fn recent(colors: &[pdf_document::Color]) -> RecentColors {
        RecentColors::from_newest_first(colors.iter().copied())
    }

    /// Issue #845: the recent colours read back as they were written,
    /// newest first, beside everything else.
    #[test]
    fn recent_colors_read_back_in_their_order() {
        let colors = [
            rgb(0xFF, 0x88, 0x00),
            rgb(0, 0, 0xFF),
            rgb(0x12, 0xAB, 0xEF),
        ];
        let state = State {
            recent_colors: recent(&colors),
            ..sample()
        };

        let text = state.serialize();
        let read = State::parse(&text);

        assert!(
            text.contains("recent-color\t#FF8800\nrecent-color\t#0000FF\nrecent-color\t#12ABEF\n"),
            "{text}"
        );
        assert_eq!(read.recent_colors.colors(), colors);
        assert!(read == state);
        assert_eq!(read.window, sample().window);
        assert_eq!(read.document_count(), 2);
    }

    /// An empty list writes no line, so a default file is what it was
    /// before recent colours were remembered.
    #[test]
    fn no_recent_colors_write_no_line() {
        assert_eq!(State::default().serialize(), "vitela-session-state\t1\n");
        assert!(!sample().serialize().contains("recent-color"));
    }

    /// A list differing only in its colours is a different file.
    #[test]
    fn recent_colors_are_part_of_what_is_written() {
        let state = State {
            recent_colors: recent(&[rgb(1, 2, 3)]),
            ..sample()
        };

        assert!(state != sample());
    }

    /// A file from before the list existed reads as no recent colours.
    #[test]
    fn a_file_without_recent_colors_reads_as_an_empty_list() {
        let read = State::parse(&sample().serialize());

        assert!(read.recent_colors.is_empty());
        assert!(read == sample());
    }

    /// A line that is not one `#RRGGBB` value costs that line only.
    #[test]
    fn a_recent_color_line_that_does_not_parse_is_skipped() {
        let text = "recent-color\t#FF8800\n\
                    recent-color\tFF8800\n\
                    recent-color\t#FF880\n\
                    recent-color\t#GG0000\n\
                    recent-color\t#00FF00\textra\n\
                    recent-color\t\n\
                    recent-color\n\
                    recent-color\t#00ff00\n";

        let read = State::parse(text);

        assert_eq!(
            read.recent_colors.colors(),
            [rgb(0xFF, 0x88, 0x00), rgb(0, 0xFF, 0)]
        );
    }

    /// More than six lines, or a colour twice: the first six distinct ones,
    /// in file order.
    #[test]
    fn recent_colors_read_back_deduplicated_and_capped_at_six() {
        let mut text = String::new();
        for level in [1, 2, 1, 3, 4, 5, 2, 6, 7, 8] {
            text.push_str(&format!("recent-color\t#{level:02X}0000\n"));
        }

        let read = State::parse(&text);

        let levels: Vec<u8> = read.recent_colors.colors().iter().map(|c| c.r).collect();
        assert_eq!(levels, [1, 2, 3, 4, 5, 6]);
        assert_eq!(
            read.serialize().matches("recent-color").count(),
            RecentColors::MAX
        );
    }

    /// Issue #853: a chosen unit reads back, and only a non-default one
    /// writes a line, so a millimetre file is what it was before.
    #[test]
    fn the_measurement_unit_reads_back_and_only_a_chosen_one_is_written() {
        use crate::app::measure_unit::MeasureUnit;
        assert!(!sample().serialize().contains("measure-unit"));
        assert_eq!(State::parse(&sample().serialize()).unit, MeasureUnit::Mm);
        for unit in [MeasureUnit::Cm, MeasureUnit::In, MeasureUnit::Pt] {
            let state = State { unit, ..sample() };
            let text = state.serialize();
            assert!(
                text.contains(&format!("measure-unit\t{}\n", unit.symbol())),
                "{text}"
            );
            let read = State::parse(&text);
            assert_eq!(read.unit, unit);
            assert!(read == state);
            assert!(state != sample());
        }
    }

    /// A unit not known here, or a damaged line, is millimetres.
    #[test]
    fn an_unknown_measurement_unit_is_millimetres() {
        use crate::app::measure_unit::MeasureUnit;
        for line in [
            "measure-unit\tfurlong",
            "measure-unit\t",
            "measure-unit",
            "measure-unit\tin\textra",
            "measure-unit\tIN",
        ] {
            assert_eq!(State::parse(line).unit, MeasureUnit::Mm, "{line:?}");
        }
        let read = State::parse("measure-unit\tpt\nmeasure-unit\tbogus\n");
        assert_eq!(read.unit, MeasureUnit::Pt);
    }
}
