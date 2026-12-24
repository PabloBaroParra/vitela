//! Groups through the window: the presses, keys, menus and edits a reader
//! makes, over a real page opened from bytes.

mod editing;
mod history;
mod offered;
mod picking;
mod saving;
mod together;

use gtk::prelude::*;
use pdf_document::{Command, PageId};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use super::act::Act;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::*;
use crate::app::state::Viewer;
use crate::app::update_content_edit_controls;
