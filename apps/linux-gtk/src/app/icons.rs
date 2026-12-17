//! The shell's own icon set: SVGs compiled into the binary and tinted as they
//! are rasterised.
//!
//! ## Why not the icon theme
//!
//! `shell`'s module docs state the rule this module had to work within: no
//! `Image::from_icon_name` anywhere in `app/`. The application ships as an
//! AppImage and a `.deb` (T-053) that must look the same on a host with a
//! different icon theme, an incomplete one, or none at all — and a theme
//! lookup that misses leaves a blank button with no error anyone sees.
//!
//! Shipping the icons removes the question. These are hand-authored in
//! `assets/icons/`, in the same line style as the reference design, and go
//! through the librsvg pipeline `brand` already uses for the application
//! mark.
//!
//! ## Why the colour is substituted rather than inherited
//!
//! `assets/README.md` records why the brand mark carries a literal fill
//! rather than `currentColor`: neither shell's SVG pipeline resolves it —
//! librsvg has no CSS context to resolve it against, and would paint black.
//! The same applies here, but an icon set needs one shape in several colours
//! (the accent for a tool, the muted grey for a disabled one), and a file per
//! colour would be the same drawing maintained six times.
//!
//! So every authored icon carries [`TINT_TOKEN`] exactly once, on the one
//! `<g>` that owns its strokes, and [`tinted`] swaps it for the colour the
//! caller wants. The files stay valid, previewable SVGs; the substitution is
//! one documented string replace with a test behind it.

use std::cell::RefCell;
use std::collections::HashMap;

use super::theme;
use gtk::gdk::Texture;
use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
use gtk::gdk_pixbuf::{Pixbuf, PixbufLoader};
use gtk::glib;
use gtk::prelude::*;
use gtk::Image;

/// The colour literal every authored icon carries where its tint goes.
///
/// Black, so an icon opened outside this application still renders as the
/// drawing it is rather than as an invisible one.
const TINT_TOKEN: &str = "#000000";

/// The shell's own accent — the same `#6b4eff` the light CSS palette uses for
/// a primary button and the active rail section (`theme` lightens it on dark). Worn by anything that is *this
/// application acting*, rather than one tool among several.
pub(crate) const ACCENT_TINT: &str = "#6b4eff";

/// The per-tool accents, taken from the reference design. Each names a tool
/// rather than a hue, so a palette change happens here and nowhere else.
///
/// Edit is the accent itself, as it is in the reference design: it is the
/// tool the application is named for.
pub(crate) const EDIT_TINT: &str = ACCENT_TINT;
pub(crate) const ANNOTATE_TINT: &str = "#14b8a6";
pub(crate) const SIGN_TINT: &str = "#ec4899";
pub(crate) const ORGANIZE_TINT: &str = "#22c55e";
pub(crate) const COMPRESS_TINT: &str = "#f59e0b";
pub(crate) const PROTECT_TINT: &str = "#6366f1";

/// Navigation and quick actions: the same secondary text colour their labels
/// use. They are a list to read, not a grid of features to pick from, and
/// six accent colours across the mode bar would compete with the one thing
/// on it that is actually highlighted — the section you are in.
pub(crate) const NEUTRAL_TINT: &str = "#51496a";

/// Anything disabled, matching the `:disabled` label colour in the shell's
/// CSS. A control with no feature behind it must not be the most colourful
/// thing on the card.
pub(crate) const MUTED_TINT: &str = "#a49fb3";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Icon {
    Home,
    Files,
    Edit,
    Annotate,
    Sign,
    Organize,
    Compress,
    Protect,
    NewFile,
    Sample,
    Delete,
    /// A capital "T". The Edit page's marker for the *text* half of page
    /// content, as `Image` is for the other half — `Edit` already means the
    /// feature as a whole (it is the Edit mode's own icon), so it cannot also mean
    /// one of the two things the feature acts on.
    Text,
    Image,
    Save,
    Print,
    /// Export pages as images. Composed rather than borrowed from
    /// `Image`: the toolbar's Output group needs the *direction* of the
    /// action visible at 24px, so the picture frame opens at its
    /// bottom-right and the arrow leaves through the gap.
    ExportImages,
    Undo,
    Redo,
    ZoomOut,
    ZoomIn,
    FitWidth,
    FitPage,
    PanelLeft,
    PanelRight,
    Previous,
    Next,
    Search,
    /// The Organize "Documents" view's keyboard path for reordering a block
    /// — the same two slots its drag offers, without a pointer.
    MoveUp,
    MoveDown,
    /// The Organize "Pages" view's two quarter-turns. A pair, not one icon
    /// mirrored at build time: the arrowhead is an asymmetric corner bracket,
    /// so a horizontal flip has to be authored, not applied.
    RotateLeft,
    RotateRight,
    /// The comments column's toggle, and the avatar of a comment without
    /// an author.
    Comments,
    /// Two chain links: the Edit PDF inspector's toggle that keeps width
    /// and height in proportion.
    AspectLock,
    /// The Edit PDF inspector's six ways to line a selection up (#886): a
    /// guide on the shared edge and two objects of different lengths.
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignTop,
    AlignMiddle,
    AlignBottom,
    /// The Edit PDF inspector's two ways to center a selection on the page
    /// (#888): the page's edges, its center mark and an object between.
    CenterHorizontal,
    CenterVertical,
    /// The Edit PDF inspector's two ways to space a selection evenly
    /// (#892): three objects of different lengths with equal gaps.
    DistributeHorizontal,
    DistributeVertical,
    /// The Edit PDF inspector's two ways to make a selection's images and
    /// shapes one size (#894): a span arrow over two boxes of that span.
    MatchWidth,
    MatchHeight,
}

/// Every icon, for the test that checks the whole set at once rather than
/// whichever one someone remembered to add a case for.
#[cfg(test)]
const ALL_ICONS: [Icon; 45] = [
    Icon::Home,
    Icon::Files,
    Icon::Edit,
    Icon::Annotate,
    Icon::Sign,
    Icon::Organize,
    Icon::Compress,
    Icon::Protect,
    Icon::NewFile,
    Icon::Sample,
    Icon::Delete,
    Icon::Text,
    Icon::Image,
    Icon::Save,
    Icon::Print,
    Icon::ExportImages,
    Icon::Undo,
    Icon::Redo,
    Icon::ZoomOut,
    Icon::ZoomIn,
    Icon::FitWidth,
    Icon::FitPage,
    Icon::PanelLeft,
    Icon::PanelRight,
    Icon::Previous,
    Icon::Next,
    Icon::Search,
    Icon::MoveUp,
    Icon::MoveDown,
    Icon::RotateLeft,
    Icon::RotateRight,
    Icon::Comments,
    Icon::AspectLock,
    Icon::AlignLeft,
    Icon::AlignCenter,
    Icon::AlignRight,
    Icon::AlignTop,
    Icon::AlignMiddle,
    Icon::AlignBottom,
    Icon::CenterHorizontal,
    Icon::CenterVertical,
    Icon::DistributeHorizontal,
    Icon::DistributeVertical,
    Icon::MatchWidth,
    Icon::MatchHeight,
];

macro_rules! icon_source {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/icons/",
            $file
        ))
    };
}

impl Icon {
    fn source(self) -> &'static str {
        match self {
            Icon::Home => icon_source!("home.svg"),
            Icon::Files => icon_source!("files.svg"),
            Icon::Edit => icon_source!("edit.svg"),
            Icon::Annotate => icon_source!("annotate.svg"),
            Icon::Sign => icon_source!("sign.svg"),
            Icon::Organize => icon_source!("organize.svg"),
            Icon::Compress => icon_source!("compress.svg"),
            Icon::Protect => icon_source!("protect.svg"),
            Icon::NewFile => icon_source!("new-file.svg"),
            Icon::Sample => icon_source!("sample.svg"),
            Icon::Delete => icon_source!("delete.svg"),
            Icon::Text => icon_source!("text.svg"),
            Icon::Image => icon_source!("image.svg"),
            Icon::Save => icon_source!("save.svg"),
            Icon::Print => icon_source!("print.svg"),
            Icon::ExportImages => icon_source!("export-images.svg"),
            Icon::Undo => icon_source!("undo.svg"),
            Icon::Redo => icon_source!("redo.svg"),
            Icon::ZoomOut => icon_source!("zoom-out.svg"),
            Icon::ZoomIn => icon_source!("zoom-in.svg"),
            Icon::FitWidth => icon_source!("fit-width.svg"),
            Icon::FitPage => icon_source!("fit-page.svg"),
            Icon::PanelLeft => icon_source!("panel-left.svg"),
            Icon::PanelRight => icon_source!("panel-right.svg"),
            Icon::Previous => icon_source!("previous.svg"),
            Icon::Next => icon_source!("next.svg"),
            Icon::Search => icon_source!("search.svg"),
            Icon::MoveUp => icon_source!("move-up.svg"),
            Icon::MoveDown => icon_source!("move-down.svg"),
            Icon::RotateLeft => icon_source!("rotate-left.svg"),
            Icon::RotateRight => icon_source!("rotate-right.svg"),
            Icon::Comments => icon_source!("comments.svg"),
            Icon::AspectLock => icon_source!("aspect-lock.svg"),
            Icon::AlignLeft => icon_source!("align-left.svg"),
            Icon::AlignCenter => icon_source!("align-center.svg"),
            Icon::AlignRight => icon_source!("align-right.svg"),
            Icon::AlignTop => icon_source!("align-top.svg"),
            Icon::AlignMiddle => icon_source!("align-middle.svg"),
            Icon::AlignBottom => icon_source!("align-bottom.svg"),
            Icon::CenterHorizontal => icon_source!("center-horizontal.svg"),
            Icon::CenterVertical => icon_source!("center-vertical.svg"),
            Icon::DistributeHorizontal => icon_source!("distribute-horizontal.svg"),
            Icon::DistributeVertical => icon_source!("distribute-vertical.svg"),
            Icon::MatchWidth => icon_source!("match-width.svg"),
            Icon::MatchHeight => icon_source!("match-height.svg"),
        }
    }
}

/// Builds an icon widget pinned to `logical_edge` and painted in `color`.
///
/// ## Why `GtkImage` and not `GtkPicture`
///
/// A `GtkPicture` keeps its paintable's aspect ratio, which means it answers
/// **height-for-width**: ask a square one how tall it is at 70px wide and it
/// says 70. Icons live in boxes next to text, and a vertical `GtkBox` measures
/// its children against the box's own width — which is the width of the widest
/// child, the label. So in the Home tool grid the icon beside a 70px-wide
/// "Annotate" claimed 70px of height, centred its 24px drawing inside that,
/// and pushed the label to the bottom of the tile, while the icon beside a
/// 30px-wide "Edit" claimed 30 and looked almost right. `set_size_request` is
/// a floor, not a ceiling, so it does not stop this.
///
/// `GtkImage` requests exactly `pixel_size` in both directions and never grows
/// with the width it is offered. That is the whole difference, and it is the
/// reason every tile's icon and label now sit at the same height.
///
/// Note for anyone scanning for rule violations: `shell`'s module doc forbids
/// `Image::from_icon_name` — the *icon-theme lookup*. This builds an empty
/// `Image` and hands it a paintable we rasterised ourselves, which asks the
/// desktop for nothing.
///
/// Re-rasterises when the monitor scale changes, for the reason
/// `brand::build_mark` does: a texture has no logical size of its own, so a
/// bitmap made for a 1x display is drawn upscaled and soft on a 2x one.
/// The colour is the caller's decision, named as its light-scheme tint; the
/// desktop's colour scheme only decides whether `theme` remaps that tint (see
/// [`retint_all`], which redraws every icon when the scheme changes).
pub(crate) fn build_icon(icon: Icon, logical_edge: i32, color: &str) -> Image {
    let image = Image::new();
    image.set_pixel_size(logical_edge);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    // Decorative: callers provide a text label or the button's accessible
    // name, so announcing the image as well would duplicate that name.
    image.set_can_target(false);
    image.update_property(&[gtk::accessible::Property::Label("")]);

    let color = color.to_string();
    draw_icon(&image, icon, logical_edge, &color);
    register(&image, icon, logical_edge, &color);

    let weak = image.downgrade();
    image.connect_notify_local(Some("scale-factor"), move |_, _| {
        if let Some(image) = weak.upgrade() {
            draw_icon(&image, icon, logical_edge, &color);
        }
    });

    image
}

/// Draws `icon` in `color` as the live colour scheme sees it: `color` is the
/// light-scheme tint the caller named, and `theme` says what it becomes now.
fn draw_icon(image: &Image, icon: Icon, logical_edge: i32, color: &str) {
    let edge = logical_edge * image.scale_factor().max(1);
    let color = theme::current_tint(color);
    image.set_paintable(icon_texture(icon, edge, &color).as_ref());
}

/// One icon widget the shell has built, as [`retint_all`] needs to redraw it.
struct Live {
    image: glib::WeakRef<Image>,
    icon: Icon,
    logical_edge: i32,
    color: String,
}

thread_local! {
    /// Every icon widget that may still be on screen.
    ///
    /// A tint is baked in at raster time, so a scheme change cannot reach an
    /// icon through CSS; something has to know which widgets to redraw. Weak
    /// references, so this never keeps a widget (or an Organize card, which
    /// builds hundreds) alive.
    static LIVE_ICONS: RefCell<Registry> = const { RefCell::new(Registry::new()) };
}

struct Registry {
    icons: Vec<Live>,
    /// Length at which dead entries are next swept out. Doubles with the live
    /// population so the sweep stays amortised-constant per registration.
    sweep_at: usize,
}

impl Registry {
    const MIN_SWEEP: usize = 256;

    const fn new() -> Self {
        Self {
            icons: Vec::new(),
            sweep_at: Self::MIN_SWEEP,
        }
    }

    fn sweep(&mut self) {
        self.icons.retain(|live| live.image.upgrade().is_some());
        self.sweep_at = (self.icons.len() * 2).max(Self::MIN_SWEEP);
    }
}

fn register(image: &Image, icon: Icon, logical_edge: i32, color: &str) {
    LIVE_ICONS.with_borrow_mut(|registry| {
        if registry.icons.len() >= registry.sweep_at {
            registry.sweep();
        }
        registry.icons.push(Live {
            image: image.downgrade(),
            icon,
            logical_edge,
            color: color.to_owned(),
        });
    });
}

/// Redraws every icon still alive in the live colour scheme. Called by
/// `theme` after a scheme change.
pub(super) fn retint_all() {
    // Snapshot first: `draw_icon` takes no registry borrow today, but the
    // texture cache is a second thread-local and this keeps the borrow short.
    let live: Vec<_> = LIVE_ICONS.with_borrow_mut(|registry| {
        registry.sweep();
        registry
            .icons
            .iter()
            .filter_map(|live| {
                Some((
                    live.image.upgrade()?,
                    live.icon,
                    live.logical_edge,
                    live.color.clone(),
                ))
            })
            .collect()
    });
    for (image, icon, logical_edge, color) in live {
        draw_icon(&image, icon, logical_edge, &color);
    }
}

thread_local! {
    /// Every drawing this shell has rasterised, by what makes it that
    /// drawing. See [`icon_texture`].
    ///
    /// Thread-local because a `GdkTexture` is not `Send` and GTK is
    /// single-threaded anyway — this is the same thread every widget is
    /// built on, and there is no second one to share with.
    static RASTERIZED: RefCell<HashMap<(Icon, i32, String), Option<Texture>>> =
        RefCell::new(HashMap::new());
}

/// `icon` rasterised at `edge` physical pixels in `color`, from the cache
/// when it has been asked for before.
///
/// ## Why this is cached at all
///
/// A drawing is a pure function of those three things: the SVG is
/// `include_str!`d, so it cannot change while the process runs, and
/// [`tinted`] and [`rasterize`] read nothing else. Two callers asking the
/// same question therefore have no way to want different answers, and a
/// `GdkTexture` is immutable and reference-counted — handing both the same
/// object is not a shortcut, it is the accurate thing to do.
///
/// The measurement that made it worth doing: every card in the Organize
/// Pages view carries a delete button, and building four hundred of them
/// spent **847 ms of the grid's 909 ms** in this pipeline, drawing one 16px
/// glyph over and over (`organize::tests::measure`). The widgets themselves
/// — a `Box`, a `Picture`, three labels and two buttons per card — were 61 ms
/// of it. So the grid was not slow because it builds a lot of widgets; it
/// was slow because it rasterised one small SVG four hundred times.
///
/// ## Why the key is the physical edge
///
/// [`draw_icon`] multiplies the caller's logical edge by the monitor scale
/// before asking, so a 2x display gets its own entry rather than the 1x
/// bitmap it would draw soft — and 16px at 2x and 32px at 1x, which really
/// are the same pixels, share one. Keying on the logical edge would get the
/// first of those wrong.
///
/// ## Why nothing is ever evicted
///
/// The key space is finite and small: the [`Icon`] enum, the handful of
/// sizes this shell asks for, and the tint constants above — all fixed at
/// compile time. A 16px RGBA texture is a kilobyte. There is no input a
/// document, a user or a plugin can supply that grows this, so a cap would
/// be guarding against a case that cannot arise.
///
/// A rasterisation that *failed* is cached as the `None` it returned, for
/// the same reason: on a desktop with no SVG pixbuf loader the answer will
/// not change, and retrying it once per card is the cost this function
/// exists to remove.
fn icon_texture(icon: Icon, edge: i32, color: &str) -> Option<Texture> {
    let key = (icon, edge, color.to_owned());
    if let Some(texture) = RASTERIZED.with_borrow(|cache| cache.get(&key).cloned()) {
        return texture;
    }
    // Rasterised outside the borrow, not inside an `or_insert_with`: nothing
    // in this pipeline reaches back into the cache today, and leaving the
    // borrow open across a call into librsvg would make that a latent
    // `BorrowMutError` rather than a compile error if it ever did.
    let texture = rasterize(tinted(icon.source(), color).as_bytes(), edge);
    RASTERIZED.with_borrow_mut(|cache| cache.insert(key, texture.clone()));
    texture
}

/// `source` with its tint token replaced by `color`.
fn tinted(source: &str, color: &str) -> String {
    source.replace(TINT_TOKEN, color)
}

/// Rasterises an SVG at `edge` physical pixels.
///
/// GDK's own texture loaders cover PNG, JPEG and TIFF only, so the SVG goes
/// through gdk-pixbuf's loader (librsvg). Sizing the loader before writing is
/// explicitly supported and makes librsvg render the vector *at* that size
/// rather than scaling a natural-size raster afterwards.
///
/// Returns `None` when the loader is unavailable — a desktop without the SVG
/// pixbuf loader installed draws the labels without their icons rather than
/// failing to start.
///
/// `pub(super)`: `brand` rasterises the application mark through this same
/// function. It used to carry its own copy; there is one SVG pipeline in this
/// shell, and it is this one.
pub(super) fn rasterize(svg: &[u8], edge: i32) -> Option<Texture> {
    Some(Texture::for_pixbuf(&rasterize_pixbuf(svg, edge)?))
}

/// The step before [`rasterize`]'s upload. Split out so the optical-grid test
/// can read the drawing back pixel by pixel — a `GdkTexture` is write-only
/// from here, a `GdkPixbuf` is not.
fn rasterize_pixbuf(svg: &[u8], edge: i32) -> Option<Pixbuf> {
    let loader = PixbufLoader::with_type("svg").ok()?;
    loader.set_size(edge, edge);
    loader.write(svg).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contract every authored icon has to hold up: exactly one tint
    /// token, so [`tinted`] colours the whole drawing and nothing else.
    ///
    /// Zero occurrences would paint a black icon on every card with no error;
    /// two would mean a shape was authored with its own literal colour and
    /// would only show up as one stroke staying black. Neither is visible in
    /// a diff, so it is checked here for the whole set at once.
    #[test]
    fn every_icon_carries_exactly_one_tint_token() {
        for icon in ALL_ICONS {
            assert_eq!(
                icon.source().matches(TINT_TOKEN).count(),
                1,
                "{icon:?} must carry the tint token exactly once"
            );
        }
    }

    /// Tinting replaces the token and leaves the drawing alone.
    #[test]
    fn tinting_swaps_the_token_for_the_requested_colour() {
        for icon in ALL_ICONS {
            let tinted_source = tinted(icon.source(), SIGN_TINT);

            assert!(tinted_source.contains(SIGN_TINT));
            assert!(!tinted_source.contains(TINT_TOKEN));
            assert_eq!(
                tinted_source.matches("<path").count(),
                icon.source().matches("<path").count()
            );
        }
    }

    /// **One drawing is rasterised once, however many widgets wear it.**
    ///
    /// The regression this exists for was a second of blocked main loop.
    /// Every Organize page card carries a delete button, and each one used to
    /// run the whole librsvg pipeline for the same 16px glyph: on a
    /// four-hundred-page assembly that was 847 ms of the 909 ms the grid took
    /// to build (`organize::tests::measure`), against 61 ms for all the
    /// widgets put together. The drawing does not depend on which card asked
    /// for it, so neither should the work.
    ///
    /// Asserted as paintable identity rather than through a call counter:
    /// what callers actually get has to be the *same* texture object, since
    /// that is what makes the four hundred cards cost one rasterisation and
    /// one upload instead of four hundred of each.
    #[gtk::test]
    fn gtk_ui_the_same_icon_at_the_same_size_and_tint_is_rasterised_once() {
        let first = build_icon(Icon::Delete, 16, ACCENT_TINT);
        let second = build_icon(Icon::Delete, 16, ACCENT_TINT);

        let paintable = first.paintable().expect("the icon rasterises");
        assert_eq!(
            Some(&paintable),
            second.paintable().as_ref(),
            "two widgets asking for one drawing must share one texture"
        );
    }

    /// The three things that make it a different drawing each get their own
    /// texture — the point of sharing is that identical requests collapse,
    /// not that different ones do.
    ///
    /// Size is the physical edge, so it also covers the scale-factor redraw:
    /// `draw_icon` multiplies the logical edge by the monitor scale, and a
    /// 2x display must not be handed the 1x bitmap it would draw soft.
    #[gtk::test]
    fn gtk_ui_a_different_icon_size_or_tint_is_its_own_texture() {
        let base = build_icon(Icon::Delete, 16, ACCENT_TINT)
            .paintable()
            .expect("the icon rasterises");

        for (label, other) in [
            ("icon", build_icon(Icon::Save, 16, ACCENT_TINT)),
            ("size", build_icon(Icon::Delete, 24, ACCENT_TINT)),
            ("tint", build_icon(Icon::Delete, 16, MUTED_TINT)),
        ] {
            assert_ne!(
                Some(&base),
                other.paintable().as_ref(),
                "a different {label} must not reuse the first drawing's texture"
            );
        }
    }

    /// The original tile/rail icon grid, measured at [`GRID_EDGE_PX`]:
    /// ink from row [`GRID_INK_TOP`] to row [`GRID_INK_BOTTOM`], which is
    /// ink at y 2.5 to 21.5 (stroke centres at 3.5 to 20.5) in the viewBox.
    const GRID_EDGE_PX: i32 = 96;
    const GRID_INK_TOP: i32 = 10;
    const GRID_INK_BOTTOM: i32 = 86;

    /// Antialiasing puts a fractional pixel at each end, and a librsvg
    /// version may round it the other way. One pixel of slack absorbs that
    /// and still fails the 16-pixel gap this test was written to catch.
    const GRID_TOLERANCE_PX: i32 = 1;

    /// The first and last rows of `icon` that have any ink in them, rendered
    /// at [`GRID_EDGE_PX`]. `bottom` is exclusive, like any half-open range.
    fn vertical_ink_bounds(icon: Icon) -> (i32, i32) {
        let svg = tinted(icon.source(), NEUTRAL_TINT);
        let pixbuf = rasterize_pixbuf(svg.as_bytes(), GRID_EDGE_PX)
            .unwrap_or_else(|| panic!("{icon:?} must rasterise"));
        assert!(
            pixbuf.has_alpha(),
            "{icon:?} must rasterise with an alpha channel"
        );
        let channels = pixbuf.n_channels() as usize;
        let rowstride = pixbuf.rowstride() as usize;
        let pixels = pixbuf.read_pixel_bytes();

        let mut bounds: Option<(i32, i32)> = None;
        for y in 0..pixbuf.height() {
            let row = &pixels[y as usize * rowstride..];
            let inked = (0..pixbuf.width()).any(|x| row[x as usize * channels + channels - 1] > 0);
            if inked {
                bounds = Some(match bounds {
                    Some((top, _)) => (top, y + 1),
                    None => (y, y + 1),
                });
            }
        }
        bounds.unwrap_or_else(|| panic!("{icon:?} rasterised to nothing at all"))
    }

    /// **Every original tile/rail icon occupies the same vertical band.**
    ///
    /// The regression this exists for was visible and confusing: the first
    /// set was authored shape by shape, so its ink ran from 60 to 80 pixels
    /// tall at this size and two icons sat three pixels off centre. Dropped
    /// into a grid of tiles — where the widget boxes are provably identical,
    /// `content` and `caption` measure the same for every tile — the icons
    /// still read as jumping up and down, and took the labels' apparent
    /// baseline with them.
    ///
    /// Widget geometry cannot catch this: as far as GTK is concerned a 24px
    /// `Picture` is a 24px `Picture` whatever is drawn inside it. Only the
    /// pixels know. So this measures them.
    #[gtk::test]
    fn gtk_ui_every_icon_is_drawn_on_the_same_optical_grid() {
        for icon in [
            Icon::Home,
            Icon::Files,
            Icon::Edit,
            Icon::Annotate,
            Icon::Sign,
            Icon::Organize,
            Icon::Compress,
            Icon::Protect,
            Icon::NewFile,
            Icon::Sample,
            Icon::Delete,
            Icon::Text,
            Icon::Image,
        ] {
            let (top, bottom) = vertical_ink_bounds(icon);
            assert!(
                (top - GRID_INK_TOP).abs() <= GRID_TOLERANCE_PX,
                "{icon:?} ink starts at row {top}, off the shared grid's {GRID_INK_TOP}"
            );
            assert!(
                (bottom - GRID_INK_BOTTOM).abs() <= GRID_TOLERANCE_PX,
                "{icon:?} ink ends at row {bottom}, off the shared grid's {GRID_INK_BOTTOM}"
            );
        }
    }

    /// Toolbar glyphs remain centred without stretching compact symbols to
    /// the tile grid. Bounds are ink rows at 96px, with the bottom exclusive.
    #[gtk::test]
    fn gtk_ui_toolbar_icons_have_centered_optical_bounds() {
        for (icon, expected_top, expected_bottom) in [
            (Icon::Save, 10, 86),
            (Icon::Print, 10, 86),
            (Icon::Undo, 20, 76),
            (Icon::Redo, 20, 76),
            (Icon::ZoomOut, 44, 52),
            (Icon::ZoomIn, 20, 76),
            (Icon::FitWidth, 10, 86),
            (Icon::FitPage, 10, 86),
            (Icon::PanelLeft, 10, 86),
            (Icon::PanelRight, 10, 86),
            (Icon::Previous, 20, 76),
            (Icon::Next, 20, 76),
            (Icon::Search, 10, 86),
            // Card-footer glyphs rather than toolbar ones, but measured by
            // the same rule and for a sharper reason: they sit in the Pages
            // view's footer immediately beside `Delete`, which is drawn on
            // the full band, so a quarter-turn arrow authored any smaller
            // would read as sitting higher than the bin next to it.
            (Icon::RotateLeft, 10, 86),
            (Icon::RotateRight, 10, 86),
        ] {
            let (top, bottom) = vertical_ink_bounds(icon);
            assert!(
                (top - expected_top).abs() <= GRID_TOLERANCE_PX,
                "{icon:?} ink starts at row {top}, expected {expected_top}"
            );
            assert!(
                (bottom - expected_bottom).abs() <= GRID_TOLERANCE_PX,
                "{icon:?} ink ends at row {bottom}, expected {expected_bottom}"
            );
            assert!(
                (top + bottom - GRID_EDGE_PX).abs() <= GRID_TOLERANCE_PX,
                "{icon:?} ink is not centred: rows {top}..{bottom}"
            );
        }
    }

    /// **An icon's height must not depend on how wide a row it is given.**
    ///
    /// This is the defect that made the Home tool grid look ragged, reduced
    /// to the one measurement that shows it. A vertical `GtkBox` measures its
    /// children against its own width — the width of the widest child, which
    /// is the label — so a widget that answers height-for-width grows
    /// vertically as the word beside it gets longer, taking the label under
    /// it down the tile with it. `GtkPicture` answers height-for-width;
    /// `GtkImage` with a `pixel_size` does not.
    ///
    /// The widths below are the real ones: 30 is "Edit", 74 is "Compress".
    /// Under `GtkPicture` this returned 30 and 74 instead of 24 and 24, which
    /// is exactly the 44px of drift that was on screen.
    #[gtk::test]
    fn gtk_ui_an_icon_keeps_its_height_however_wide_a_row_it_is_given() {
        let icon = build_icon(Icon::Sign, 24, NEUTRAL_TINT);

        for width in [-1, 24, 30, 74, 200] {
            let (minimum, natural, _, _) = icon.measure(gtk::Orientation::Vertical, width);
            assert_eq!(
                (minimum, natural),
                (24, 24),
                "the icon claimed a different height when offered {width}px of width"
            );
        }
    }

    /// Every icon has to survive the real librsvg pipeline at the three sizes
    /// the shell asks for. A malformed path would otherwise reach a user as a
    /// silently missing icon.
    #[gtk::test]
    fn gtk_ui_every_icon_rasterises_at_toolbar_and_panel_sizes() {
        for icon in ALL_ICONS {
            for edge in [16, 18, 24] {
                let svg = tinted(icon.source(), NEUTRAL_TINT);
                let texture = rasterize(svg.as_bytes(), edge)
                    .unwrap_or_else(|| panic!("{icon:?} must rasterise at {edge}px"));
                assert_eq!(texture.width(), edge);
                assert_eq!(texture.height(), edge);
            }
        }
    }
}
