// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scratch folders for xtask's own tests, one path per run.
//!
//! A test that writes files writes them under
//! `<temp>/pharmakos-xtask-tests/<process id>-<area>-<name>`: the process id
//! is the run's, so two runs at once (two worktrees' checks, or a
//! `ci --quick` beside a full `ci`) never clear or read each other's
//! folders, and the area and the name are the test's. A fixed folder was
//! shared by every run, and one run's clearing could empty it under
//! another's test.
//!
//! Two tests of one run never hold one folder at once: a folder name in use
//! is refused, so a test that reuses another's name fails at once, naming it,
//! rather than now and then when the two happen to overlap. That also refuses
//! two pairs that spell one name (`ci` and `scope-output`, `ci-scope` and
//! `output`).
//!
//! A folder is cleared when it is made, since a run of the same process id
//! may have left one behind, and removed when its [`Scratch`] drops. A failed
//! removal is a failure of the test, never passed over; a test that is
//! already failing keeps its folder and names it, so it can be looked at.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The folders this run's guards hold now.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Takes `path` for one guard, or names the clash. A poisoned lock is a
/// test that panicked while it held it, and the set it left is still whole,
/// so it is read on.
fn take(path: &Path) {
    let mut in_use = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(
        in_use.insert(path.to_path_buf()),
        "{} is already a scratch folder of this run: give this test a name of its own",
        path.display()
    );
}

/// Gives `path` back.
fn give_back(path: &Path) {
    IN_USE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(path);
}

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
        take(&path);
        // The guard first, so a failure below gives the name back.
        let guard = Scratch { path };
        match fs::remove_dir_all(&guard.path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!("clearing {}: {error}", guard.path.display()),
        }
        if let Err(error) = fs::create_dir_all(&guard.path) {
            panic!("making {}: {error}", guard.path.display());
        }
        guard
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
        give_back(&self.path);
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
        // Given back, the name can be taken again.
        drop(Scratch::new("scratch", "left-behind"));
    }

    /// A name in use is refused, and so is another pair that spells it.
    #[test]
    fn a_name_in_use_is_refused() {
        let held = Scratch::new("scratch", "held-twice");
        let again = std::panic::catch_unwind(|| Scratch::new("scratch", "held-twice"));
        assert!(again.is_err(), "a second guard on one folder is refused");
        let other = std::panic::catch_unwind(|| Scratch::new("scratch-held", "twice"));
        assert!(
            other.is_err(),
            "another pair spelling the same name is refused"
        );
        assert!(
            held.is_dir(),
            "the refusal leaves the holder's folder alone"
        );
    }

    /// A test that is failing keeps its folder, for a look.
    #[test]
    fn a_failing_test_keeps_its_folder() {
        let kept = path("scratch", "failing");
        let failed = std::thread::spawn(|| {
            let _folder = Scratch::new("scratch", "failing");
            panic!("the test fails");
        })
        .join();
        assert!(failed.is_err());
        assert!(kept.is_dir(), "the folder is kept");
        fs::remove_dir_all(&kept).expect("the kept folder is removed");
        // The failing guard gave its name back.
        drop(Scratch::new("scratch", "failing"));
    }
}
