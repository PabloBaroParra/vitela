//! A tab's file outside the app: shown in the file manager, or its path
//! copied.
//!
//! **Reveal** asks the session's file manager to open the file's folder with
//! the file selected — `org.freedesktop.FileManager1.ShowItems`, the call
//! Nautilus, Dolphin, Nemo, Caja and Thunar all answer on the session bus.
//! When nothing answers it (no file manager running or installed, or one
//! that does not speak the interface), the folder holding the file is opened
//! with the default handler for its `file://` URI instead, which shows the
//! folder without the selection. Both stay on this machine: the session bus
//! and a local handler, no network.
//!
//! The two calls go through a [`Launcher`], which the tests replace with one
//! that records what it was asked and answers as told — so the call is
//! checked without a file manager popping up.

#[cfg(test)]
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::app::i18n::tr_args;
use crate::app::state::Viewer;

/// The file manager's well-known name on the session bus.
pub(super) const FILE_MANAGER_BUS: &str = "org.freedesktop.FileManager1";
/// Its object path.
pub(super) const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
/// Its interface.
pub(super) const FILE_MANAGER_INTERFACE: &str = "org.freedesktop.FileManager1";
/// The method that shows files selected in their folders.
pub(super) const SHOW_ITEMS: &str = "ShowItems";
/// How long the file manager has to answer before the folder is opened
/// instead. D-Bus activation of a file manager that is not running yet takes
/// a moment.
const SHOW_ITEMS_TIMEOUT_MS: i32 = 5_000;

/// What a call either succeeded with or failed for, said in words.
pub(super) type Done = Box<dyn FnOnce(Result<(), String>)>;

/// `ShowItems(as uris, s startup_id)` for one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ShowItems {
    pub(super) uris: Vec<String>,
    /// Empty: the window that asked is not handing over a startup
    /// notification, and the file manager raises itself as it would anyway.
    pub(super) startup_id: String,
}

impl ShowItems {
    pub(super) fn for_path(path: &Path) -> Self {
        Self {
            uris: vec![gio::File::for_path(path).uri().into()],
            startup_id: String::new(),
        }
    }

    /// The call's parameters, typed `(ass)` as the interface declares them.
    pub(super) fn parameters(&self) -> glib::Variant {
        (self.uris.clone(), self.startup_id.clone()).to_variant()
    }
}

/// The `file://` URI of the folder holding `path`. `None` for a path with no
/// folder above it.
pub(super) fn folder_uri(path: &Path) -> Option<String> {
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())?;
    Some(gio::File::for_path(folder).uri().into())
}

/// The two ways to show a file outside the app.
pub(super) trait Launcher {
    /// Asks the file manager to show `call`'s files selected.
    fn show_items(&self, call: ShowItems, done: Done);
    /// Opens the folder at `uri` with its default handler.
    fn open_folder(&self, uri: &str, done: Done);
}

/// The real one: the session bus, then the default handler.
struct SessionLauncher;

impl Launcher for SessionLauncher {
    fn show_items(&self, call: ShowItems, done: Done) {
        gio::bus_get(
            gio::BusType::Session,
            None::<&gio::Cancellable>,
            move |connection| {
                let connection = match connection {
                    Ok(connection) => connection,
                    Err(error) => return done(Err(error.message().to_owned())),
                };
                connection.call(
                    Some(FILE_MANAGER_BUS),
                    FILE_MANAGER_PATH,
                    FILE_MANAGER_INTERFACE,
                    SHOW_ITEMS,
                    Some(&call.parameters()),
                    None,
                    gio::DBusCallFlags::NONE,
                    SHOW_ITEMS_TIMEOUT_MS,
                    None::<&gio::Cancellable>,
                    move |reply| done(reply.map(|_| ()).map_err(|e| e.message().to_owned())),
                );
            },
        );
    }

    fn open_folder(&self, uri: &str, done: Done) {
        gio::AppInfo::launch_default_for_uri_async(
            uri,
            None::<&gio::AppLaunchContext>,
            None::<&gio::Cancellable>,
            move |result| done(result.map_err(|e| e.message().to_owned())),
        );
    }
}

#[cfg(test)]
thread_local! {
    /// The launcher the tests put in place of the session's.
    static TEST_LAUNCHER: RefCell<Option<Rc<dyn Launcher>>> = const { RefCell::new(None) };
}

/// Puts `launcher` in place of the session's until the returned guard drops.
#[cfg(test)]
pub(super) fn replace_launcher(launcher: Rc<dyn Launcher>) -> LauncherGuard {
    TEST_LAUNCHER.with_borrow_mut(|slot| *slot = Some(launcher));
    LauncherGuard
}

/// Puts the session's launcher back when dropped — a panicking test included,
/// since every `#[gtk::test]` shares one thread.
#[cfg(test)]
pub(super) struct LauncherGuard;

#[cfg(test)]
impl Drop for LauncherGuard {
    fn drop(&mut self) {
        TEST_LAUNCHER.with_borrow_mut(|slot| *slot = None);
    }
}

fn launcher() -> Rc<dyn Launcher> {
    #[cfg(test)]
    if let Some(launcher) = TEST_LAUNCHER.with_borrow(Clone::clone) {
        return launcher;
    }
    Rc::new(SessionLauncher)
}

/// Shows `path` in the file manager, falling back to opening its folder,
/// and says on the status line which happened — or why neither did.
pub(super) fn reveal(viewer: &Viewer, path: &Path) {
    let launcher = launcher();
    let name = display_name(path);
    let folder = folder_uri(path);
    let viewer = viewer.clone();
    let fallback = Rc::clone(&launcher);
    launcher.show_items(
        ShowItems::for_path(path),
        Box::new(move |shown| {
            let shown_error = match shown {
                Ok(()) => {
                    viewer.info(&tr_args("tabs-revealed", &[("name", name.into())]));
                    return;
                }
                Err(error) => error,
            };
            let Some(folder) = folder else {
                viewer.fail(&tr_args(
                    "tabs-reveal-failed",
                    &[("name", name.into()), ("reason", shown_error.into())],
                ));
                return;
            };
            fallback.open_folder(
                &folder,
                Box::new(move |opened| match opened {
                    Ok(()) => viewer.info(&tr_args("tabs-folder-opened", &[("name", name.into())])),
                    Err(error) => viewer.fail(&tr_args(
                        "tabs-reveal-failed",
                        &[("name", name.into()), ("reason", error.into())],
                    )),
                }),
            );
        }),
    );
}

/// Puts `path` on the clipboard as text, and says so.
pub(super) fn copy_path(viewer: &Viewer, path: &Path) {
    viewer.scroll.clipboard().set_text(&path.to_string_lossy());
    viewer.info(&tr_args(
        "tabs-path-copied",
        &[("name", display_name(path).into())],
    ));
}

/// The file's name as the status line shows it.
fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn show_items_names_the_file_as_one_file_uri_with_no_startup_id() {
        let call = ShowItems::for_path(Path::new("/home/ana/Informes/año 2026.pdf"));
        assert_eq!(
            call.uris,
            ["file:///home/ana/Informes/a%C3%B1o%202026.pdf"],
            "escaped as a URI"
        );
        assert_eq!(call.startup_id, "");
        let parameters = call.parameters();
        assert_eq!(parameters.type_().as_str(), "(ass)");
        assert_eq!(
            parameters.get::<(Vec<String>, String)>(),
            Some((call.uris.clone(), String::new()))
        );
    }

    #[test]
    fn the_folder_uri_is_the_folder_holding_the_file() {
        assert_eq!(
            folder_uri(Path::new("/srv/my docs/a.pdf")).as_deref(),
            Some("file:///srv/my%20docs")
        );
        assert_eq!(folder_uri(Path::new("/a.pdf")).as_deref(), Some("file:///"));
        assert_eq!(folder_uri(&PathBuf::from("/")), None);
    }

    #[test]
    fn the_bus_names_are_the_freedesktop_file_manager_interface() {
        assert!(gio::dbus_is_name(FILE_MANAGER_BUS));
        assert!(glib::Variant::is_object_path(FILE_MANAGER_PATH));
        assert!(gio::dbus_is_interface_name(FILE_MANAGER_INTERFACE));
        assert!(gio::dbus_is_member_name(SHOW_ITEMS));
    }
}
