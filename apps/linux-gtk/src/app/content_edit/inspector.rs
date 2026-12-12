//! Physical dimensions in the Edit PDF sidebar. A selection keeps its own
//! page number even if the user scrolls to another page.

use gtk::prelude::*;
use gtk::{Box as GtkBox, Label, Orientation};
use pdf_document::Rect;
use pdf_render::PageRotation;

use crate::app::i18n::{dimensions_mm, tr_args};
use crate::app::state::{DocumentSession, Viewer};

#[derive(Clone)]
pub(crate) struct Inspector {
    pub(crate) root: GtkBox,
    title: Label,
    size: Label,
}

impl Inspector {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("edit-notice");
        root.set_visible(false);
        let title = Label::new(None);
        title.add_css_class("edit-card-title");
        let size = Label::new(None);
        for label in [&title, &size] {
            label.set_xalign(0.0);
            label.set_wrap(true);
            root.append(label);
        }
        Self { root, title, size }
    }
}

fn selected(session: &DocumentSession) -> Option<(&'static str, usize, Rect)> {
    if let Some(editor) = &session.content_editor {
        return Some(("edit-inspector-text", editor.page_index, editor.run.bbox));
    }
    if let Some(group) = &session.content_selection {
        return Some((
            "edit-inspector-group",
            group.page_index,
            super::multi::union(&group.members)?,
        ));
    }
    if let Some(text) = &session.selected_text_block {
        return Some(("edit-inspector-text", text.page_index, text.run.bbox));
    }
    if let Some(image) = &session.selected_image {
        return Some(("edit-inspector-image", image.page_index, image.item.bbox));
    }
    session
        .selected_path
        .as_ref()
        .map(|shape| ("edit-inspector-shape", shape.page_index, shape.item.bbox))
}

fn summary(session: &DocumentSession) -> Option<(String, String)> {
    let (key, index, size) = if let Some((key, index, rect)) = selected(session) {
        // Content boxes are unrotated PDF coordinates; page slots already
        // include the turn, so only swap the axes for selected objects.
        let page = session.pages.get(index)?;
        let (width, height) = match page.rotation() {
            PageRotation::Clockwise90 | PageRotation::Clockwise270 => (rect.height, rect.width),
            _ => (rect.width, rect.height),
        };
        (key, index, dimensions_mm(width, height, 1))
    } else {
        let index = session.last_visible.map_or(0, |(first, _)| first);
        let page = session.pages.get(index)?;
        (
            "edit-inspector-page",
            index,
            dimensions_mm(page.width_pt.into(), page.height_pt.into(), 0),
        )
    };
    Some((tr_args(key, &[("page", (index + 1).into())]), size))
}

pub(crate) fn refresh(viewer: &Viewer) {
    let inspector = &viewer.edit_panel.inspector;
    let summary = viewer.state.borrow().session.as_ref().and_then(summary);
    let Some((title, size)) = summary else {
        inspector.root.set_visible(false);
        return;
    };
    inspector.title.set_text(&title);
    inspector.size.set_text(&size);
    inspector.root.set_visible(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::{block, resolve_click, test_support::Fixture};
    use crate::app::i18n::{speak, Language};

    #[gtk::test]
    fn gtk_ui_inspector_follows_the_visible_page_and_hides_without_a_document() {
        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let inspector = &viewer.edit_panel.inspector;
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("document");
            let mut second = crate::app::test_fixtures::page_slot(gtk::Overlay::new());
            second.width_pt = 612.0;
            second.height_pt = 792.0;
            session.pages.push(second);
            session.last_visible = Some((1, 1));
        }
        refresh(viewer);
        assert_eq!(inspector.title.text(), "Page 2");
        assert_eq!(inspector.size.text(), "216 × 279 mm");
        viewer.state.borrow_mut().session = None;
        refresh(viewer);
        assert!(!inspector.root.get_visible());
    }

    #[gtk::test]
    fn gtk_ui_inspector_returns_to_the_rotated_page_when_text_is_cleared() {
        let _language = speak(Language::Spanish);
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let inspector = &viewer.edit_panel.inspector;
        resolve_click(viewer, 0, Fixture::middle(&fixture.runs[0]));
        assert!(inspector.root.get_visible());
        assert_eq!(inspector.title.text(), "Texto · Página 1");
        assert!(inspector.size.text().contains(','));
        block::clear(viewer);
        assert_eq!(inspector.title.text(), "Página 1");
        assert_eq!(inspector.size.text(), "297 × 210 mm");
    }
}
