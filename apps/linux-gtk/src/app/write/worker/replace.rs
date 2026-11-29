//! The replacing write: bytes go to a temporary file beside the destination,
//! which then takes its place in one rename.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Puts `bytes` where `destination` names, all of them or none: they are
/// written to a temporary file beside it, which then takes its place in one
/// rename. A write that fails leaves whatever was there.
///
/// It replaces exactly the path it is given. A destination that is a
/// symbolic link is replaced as a link would be by any rename — the link
/// goes, a file takes its name — because the path was chosen by the caller
/// and checked on the main thread, and following a link here would write
/// somewhere neither of those saw. The one caller that means "the file this
/// link points at" resolves it first (`in_place::through_links`) and passes
/// that.
///
/// A file that is replaced hands its permission mode to the one replacing
/// it, so a document its owner kept private does not come back readable by
/// whatever the umask allows. See [`create_temporary`] for how the temporary
/// file avoids being wider than either on the way.
pub(in super::super) fn atomic_write(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let temporary = temporary_beside(destination)?;
    // Read before anything is created; `None` for a file that is new.
    let replaced = fs::metadata(destination)
        .ok()
        .map(|metadata| metadata.permissions());
    write_temporary(&temporary, bytes, replaced)?;
    fs::rename(&temporary, destination).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
}

/// Writes `bytes` to a new `temporary` file and syncs them, giving it the
/// `replaced` file's mode when there is one ([`create_temporary`] says why).
/// A temporary file this created is removed again if any of it fails; one
/// that was already there is not this write's to remove.
pub(super) fn write_temporary(
    temporary: &Path,
    bytes: &[u8],
    replaced: Option<fs::Permissions>,
) -> Result<(), String> {
    let mut file =
        create_temporary(temporary, replaced.is_some()).map_err(|error| error.to_string())?;
    let written = (|| {
        file.write_all(bytes)?;
        // Through the open handle: the mode may be one that would not let
        // this process open the file for writing again. A mode that cannot
        // be applied fails the write — the file is not put in place with
        // another.
        if let Some(permissions) = replaced {
            file.set_permissions(permissions)?;
        }
        file.sync_all()
    })();
    written.map_err(|error| {
        let _ = fs::remove_file(temporary);
        error.to_string()
    })
}

/// The temporary file [`atomic_write`] writes before renaming it over
/// `destination`: a sibling, so the rename never crosses a file system.
pub(crate) fn temporary_beside(destination: &Path) -> Result<PathBuf, String> {
    let parent = destination
        .parent()
        .ok_or_else(|| "destination has no parent directory".to_string())?;
    Ok(parent.join(format!(
        ".{}.{}.tmp",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("document.pdf"),
        std::process::id()
    )))
}

/// Creates [`atomic_write`]'s temporary file, which must not exist yet.
///
/// When it is `replacing` a file it starts out readable by its owner alone:
/// it holds the document from the first byte, and the file it will replace
/// may be private. `atomic_write` gives it that file's mode once the bytes
/// are in. With nothing to replace it is created as any new file is — under
/// the umask, which is the mode the finished file keeps, so it is never
/// wider than what it becomes.
fn create_temporary(temporary: &Path, replacing: bool) -> std::io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if replacing {
        options.mode(0o600);
    }
    options.open(temporary)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::super::test_support::{mode_of, Folder};
    use super::{atomic_write, create_temporary, temporary_beside};

    #[test]
    fn a_failed_atomic_write_does_not_delete_a_preexisting_temporary_file() {
        let directory = std::env::temp_dir().join(format!(
            "linux-gtk-atomic-write-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock is after the Unix epoch")
                .as_nanos()
        ));
        fs::create_dir(&directory).expect("create isolated temporary directory");
        let destination = directory.join("document.pdf");
        let temporary = temporary_beside(&destination).expect("a sibling");
        fs::write(&temporary, b"another save owns this file").expect("seed colliding temporary");

        let result = atomic_write(&destination, b"new PDF bytes");

        assert!(result.is_err());
        assert_eq!(
            fs::read(&temporary).expect("preexisting temporary remains"),
            b"another save owns this file"
        );
        fs::remove_dir_all(&directory).expect("remove isolated temporary directory");
    }

    #[test]
    fn an_atomic_write_persists_the_complete_destination_bytes() {
        let directory = std::env::temp_dir().join(format!(
            "linux-gtk-atomic-write-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock is after the Unix epoch")
                .as_nanos()
        ));
        fs::create_dir(&directory).expect("create isolated temporary directory");
        let destination = directory.join("document.pdf");

        atomic_write(&destination, b"complete PDF bytes").expect("persist destination");

        assert_eq!(
            fs::read(&destination).expect("read persisted destination"),
            b"complete PDF bytes"
        );
        fs::remove_dir_all(&directory).expect("remove isolated temporary directory");
    }

    fn set_mode(path: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set the mode");
    }

    /// The rename puts a new file where the old one was; without carrying
    /// the mode over, a file its owner had kept private would come back
    /// readable by whatever the umask allows.
    #[test]
    fn an_atomic_write_keeps_the_mode_of_the_file_it_replaces() {
        let folder = Folder::new("mode");
        let destination = folder.0.join("document.pdf");
        for mode in [0o600, 0o640, 0o664] {
            fs::write(&destination, b"before").expect("seed the destination");
            set_mode(&destination, mode);

            atomic_write(&destination, b"after").expect("replace the destination");

            assert_eq!(mode_of(&destination), mode, "{mode:o}");
            assert_eq!(fs::read(&destination).expect("the file"), b"after");
        }
    }

    /// The path it is given is the path it replaces. A link is replaced as
    /// a rename replaces one — it does not send the bytes to whatever the
    /// link points at, which nothing upstream chose or checked.
    #[test]
    fn an_atomic_write_replaces_a_link_rather_than_following_it() {
        let folder = Folder::new("link");
        let real = folder.0.join("real.pdf");
        let link = folder.0.join("link.pdf");
        fs::write(&real, b"before").expect("seed the real file");
        std::os::unix::fs::symlink(&real, &link).expect("link to it");

        atomic_write(&link, b"after").expect("replace the link");

        let replaced = fs::symlink_metadata(&link).expect("the destination");
        assert!(
            replaced.file_type().is_file(),
            "a file took the link's name"
        );
        assert_eq!(fs::read(&link).expect("the destination"), b"after");
        assert_eq!(
            fs::read(&real).expect("the real file"),
            b"before",
            "what the link pointed at is untouched"
        );
        assert_eq!(folder.names(), ["link.pdf", "real.pdf"]);
    }

    /// A link to nothing is no different: the write lands on its name.
    #[test]
    fn an_atomic_write_does_not_create_what_a_dangling_link_names() {
        let folder = Folder::new("dangling");
        let link = folder.0.join("link.pdf");
        std::os::unix::fs::symlink("real.pdf", &link).expect("a link to nothing");

        atomic_write(&link, b"after").expect("replace the link");

        assert_eq!(folder.names(), ["link.pdf"]);
        assert_eq!(fs::read(&link).expect("the destination"), b"after");
    }

    /// The temporary file holds the document from its first byte, so while
    /// it stands in for a file that may be private it is its owner's alone —
    /// whatever the umask would have allowed.
    #[test]
    fn the_temporary_file_for_a_replacement_starts_out_private() {
        let folder = Folder::new("temporary-private");
        let temporary = folder.0.join(".document.pdf.tmp");

        let file = create_temporary(&temporary, true).expect("create it");

        assert_eq!(mode_of(&temporary), 0o600);
        drop(file);
    }

    /// With nothing to replace there is nothing to be more private than:
    /// the file is created as any new one, under the umask.
    #[test]
    fn the_temporary_file_for_a_new_destination_is_an_ordinary_new_file() {
        let folder = Folder::new("temporary-new");
        let ordinary = folder.0.join("ordinary");
        fs::write(&ordinary, b"").expect("an ordinary new file");
        let temporary = folder.0.join(".document.pdf.tmp");

        let file = create_temporary(&temporary, false).expect("create it");

        assert_eq!(mode_of(&temporary), mode_of(&ordinary));
        drop(file);
    }

    #[test]
    fn a_new_destination_is_created_as_any_new_file_is() {
        let folder = Folder::new("new-mode");
        let ordinary = folder.0.join("ordinary");
        fs::write(&ordinary, b"").expect("an ordinary new file");
        let destination = folder.0.join("document.pdf");

        atomic_write(&destination, b"after").expect("create the destination");

        assert_eq!(mode_of(&destination), mode_of(&ordinary));
    }

    #[test]
    fn the_temporary_file_is_a_hidden_sibling_named_for_this_process() {
        assert_eq!(
            temporary_beside(std::path::Path::new("/home/user/report.pdf")),
            Ok(std::path::PathBuf::from(format!(
                "/home/user/.report.pdf.{}.tmp",
                std::process::id()
            )))
        );
    }
}
