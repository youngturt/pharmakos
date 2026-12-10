// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scratch folders for xtask's own tests, one path per run.
//!
//! A test that writes files writes them under
//! `<temp>/pharmakos-xtask-tests/<process id>-<area>-<name>`: the process id
//! is the run's, so two runs at once (two worktrees, or the pre-push hook's
//! run beside the full check) never clear or read each other's folders, and
//! the area and the name are the test's, so two tests of one run never share
//! one. A fixed folder was shared by every run, and one run's clearing could
//! empty it under another's test.
//!
//! A folder is cleared when it is made, since a run of the same process id
//! may have left one behind, and removed when its [`Scratch`] drops. A failed
//! removal is a failure of the test, never passed over; a test that is
//! already failing keeps its folder and names it, so it can be looked at.

use std::fs;
use std::io::ErrorKind;
use std::ops::Deref;
use std::path::{Path, PathBuf};

/// The parent every run's folders sit in.
const ROOT: &str = "pharmakos-xtask-tests";

/// The path of this run's folder for `area` and `name`, which nothing makes:
/// for a test that needs a path no folder holds.
pub(crate) fn path(area: &str, name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(ROOT)
        .join(format!("{}-{area}-{name}", std::process::id()))
}

/// One empty folder of this run's, removed when it drops.
pub(crate) struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// This run's folder for `area` and `name`, cleared and made empty.
    pub(crate) fn new(area: &str, name: &str) -> Scratch {
        let path = path(area, name);
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!("clearing {}: {error}", path.display()),
        }
        if let Err(error) = fs::create_dir_all(&path) {
            panic!("making {}: {error}", path.display());
        }
        Scratch { path }
    }
}

impl Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("kept for a look: {}", self.path.display());
            return;
        }
        match fs::remove_dir_all(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!("removing {}: {error}", self.path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each folder is the run's and the test's own, starts empty, and goes
    /// when its guard drops.
    #[test]
    fn a_folder_is_the_runs_own_and_goes_when_dropped() {
        let id = std::process::id().to_string();
        let left = path("scratch", "left-behind");
        fs::create_dir_all(&left).expect("a folder an earlier run left");
        fs::write(left.join("stale.txt"), "stale\n").expect("a stale file");
        let folder = Scratch::new("scratch", "left-behind");
        assert!(folder.is_dir());
        assert!(
            !folder.join("stale.txt").exists(),
            "an earlier run's file is cleared"
        );
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name")
            .to_owned();
        assert_eq!(name, format!("{id}-scratch-left-behind"));
        let other = Scratch::new("scratch", "another");
        assert_ne!(*folder, *other);
        fs::write(folder.join("inside.txt"), "x").expect("a file inside");
        let gone = folder.to_path_buf();
        drop(folder);
        assert!(!gone.exists());
    }
}
