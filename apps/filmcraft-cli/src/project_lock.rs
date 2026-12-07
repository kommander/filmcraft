//! One saving run at a time per project file.
//!
//! A `--save` run reads the project, edits it and writes the whole file back, so two at once would
//! silently drop the edits of whichever saved first (#3924). Each run holds an OS lock from before
//! its read until it exits; the next one waits, then reads what the first one saved.
//!
//! The lock is on a file next to the project, not on the project: a save replaces the project's
//! inode, and on Windows a locked file can't be read by other processes. The OS drops the lock when
//! the process ends, however it ends, so a crash leaves nothing stale. The file itself stays, since
//! removing it would let one run wait on the old file while another locks a new one.

use crate::args::Args;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// Most bytes of the project's file name kept in the lock's name; the rest of the 255-byte limit
/// is left for the leading dot and `.lock`.
const MAX_NAME_BYTES: usize = 200;

fn lock_path(project: &Path) -> PathBuf {
    let name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    project.with_file_name(format!(".{}.lock", &name[..name.floor_char_boundary(MAX_NAME_BYTES)]))
}

/// Do two paths name one file, whether or not it exists yet? A `--project` this run creates has
/// no file to resolve, so the folder is resolved instead, which does exist, and the file name is
/// compared in it.
fn same_file(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let resolved = |p: &str| -> Option<PathBuf> {
        let p = Path::new(p);
        if let Ok(x) = std::fs::canonicalize(p) {
            return Some(x);
        }
        let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Some(std::fs::canonicalize(dir).ok()?.join(p.file_name()?))
    };
    matches!((resolved(a), resolved(b)), (Some(a), Some(b)) if a == b)
}

/// The path this run saves over, when that is the file it opens. `--save-as` somewhere else replaces
/// that file whatever it held, so there is no edit of its to lose.
///
/// The lock goes by this path as written, not by where a symlink points. A save replaces the link
/// itself, so resolving it would give the runs before and after that save different locks.
///
/// A `--project` in a folder that does not exist is an error here, before anything else, the same
/// one `Backend::open` would give: no lock can be put beside it, and nothing can create it.
///
/// A `--project` whose folder is there but whose file is not is one this run starts
/// ([`crate::new_project_path`]), and it takes the lock before `Backend::open` looks: a second run
/// then waits here and goes on to open what the first one saved, instead of starting another
/// project over it. A project that exists but isn't a file gets no lock file beside it, and opening
/// it reports why.
fn saved_in_place(a: &Args) -> Result<Option<&Path>, String> {
    // `--bridge` with `--project` is a usage error, which `Backend::open` reports
    let Some(project) = a.opt("--project").filter(|_| a.opt("--bridge").is_none()) else { return Ok(None) };
    match Path::new(project).metadata() {
        Ok(meta) if meta.is_file() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && crate::new_project_path(project).is_none() => return Err(format!("{project}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Ok(None),
    }
    match a.opt("--save-as") {
        Some(target) if same_file(target, project) => Ok(Some(Path::new(target))),
        None if a.flag("--save") => Ok(Some(Path::new(project))),
        _ => Ok(None),
    }
}

/// Lock `project`, calling `waiting` first if another run holds the lock.
fn lock(project: &Path, waiting: impl FnOnce()) -> std::io::Result<File> {
    let file = File::options().create(true).truncate(false).read(true).write(true).open(lock_path(project))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            waiting();
            file.lock()?;
        }
        Err(TryLockError::Error(e)) => return Err(e),
    }
    Ok(file)
}

/// Take the project's lock if this run saves over the file it opens, or exit if `--project` is
/// missing. Call it before opening the project and keep the result until the save is done. Blocks
/// while another run holds the lock, which is fine here: nothing else is running yet. A lock that
/// can't be had (a read-only folder, a file system without locks) is a warning and not an error, so
/// that saving works where it did.
pub fn for_save(a: &Args) -> Option<File> {
    let project = saved_in_place(a).unwrap_or_else(|e| crate::fail(e))?;
    let shown = project.display();
    let waiting = || crate::diag(format_args!("filmcraft-cli: waiting for another run saving {shown}"));
    match lock(project, waiting) {
        Ok(file) => Some(file),
        Err(e) => {
            crate::diag(format_args!("filmcraft-cli: warning: can't lock {shown} ({e}); another run saving it now could overwrite these edits"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Args {
        Args::parse(list.iter().map(|s| s.to_string()))
    }

    /// The moment between this check and `Backend::open` can't be hit on demand, so this pins the
    /// decisions that close it: a run never goes on to open a project whose folder isn't there, and
    /// a run that starts a project takes its lock first, however its paths are spelt, so a second
    /// run opens what it saved rather than starting another one over it.
    #[test]
    fn a_project_that_is_not_there_is_refused_or_locked_before_anything_opens_it() {
        let name = format!("fc-cli-gone-{}.fcproj", std::process::id());
        let gone = std::env::temp_dir().join(&name);
        let gone = gone.to_str().unwrap();
        let alias = std::env::temp_dir().join(".").join(&name);
        let alias = alias.to_str().unwrap();
        let dotted = format!("./{name}");
        // in a folder that doesn't exist either, so no part of either spelling can be resolved
        let new_dir = std::env::temp_dir().join(format!("fc-cli-new-dir-{}", std::process::id()));
        let in_new_dir = new_dir.join("p.fcproj");
        let in_new_dir = in_new_dir.to_str().unwrap();
        let in_new_dir_alias = new_dir.join(".").join("p.fcproj");
        let in_new_dir_alias = in_new_dir_alias.to_str().unwrap();
        // a folder that is not there: still refused, before anything opens or creates
        for list in [
            &["--project", in_new_dir, "--save", "exec"][..],
            &["--project", in_new_dir, "--save-as", in_new_dir_alias, "exec"],
            &["--project", in_new_dir, "exec"],
        ] {
            let error = saved_in_place(&args(list)).unwrap_err();
            assert!(error.starts_with(list[1]), "{list:?}: {error}");
        }
        // a project this run starts and saves in place: locked first, however the two paths are spelt
        for list in [
            &["--project", gone, "--save", "exec"][..],
            &["--project", gone, "--save-as", gone, "exec"],
            &["--project", gone, "--save-as", alias, "exec"],
            &["--project", &name, "--save-as", &dotted, "exec"],
        ] {
            assert!(saved_in_place(&args(list)).unwrap().is_some(), "{list:?} saves in place, so it takes the lock");
        }
        // saved somewhere else, or not saved at all: that file is replaced whatever it held, so no lock
        for list in [&["--project", gone, "--save-as", "other.fcproj", "exec"][..], &["--project", gone, "exec"]] {
            assert_eq!(saved_in_place(&args(list)), Ok(None), "{list:?}");
        }
        // --project with --bridge is a usage error, which `Backend::open` reports
        assert_eq!(saved_in_place(&args(&["--bridge", "127.0.0.1:1", "--project", gone, "--save", "exec"])), Ok(None));
    }

    #[test]
    fn the_lock_sits_next_to_the_project() {
        assert_eq!(lock_path(Path::new("/a/b/p.fcproj")), Path::new("/a/b/.p.fcproj.lock"));
        assert_eq!(lock_path(Path::new("p.fcproj")), Path::new(".p.fcproj.lock"));
    }

    #[test]
    fn a_long_project_name_still_gets_a_lock_name_the_file_system_takes() {
        for name in ["a".repeat(255), "é".repeat(127)] {
            let lock = lock_path(Path::new(&name));
            let lock = lock.to_str().unwrap();
            assert!(lock.len() <= 255, "{} bytes", lock.len());
            assert!(lock.ends_with(".lock"));
        }
    }
}
