//! The recent-files store's *app-layer* seams (`architecture.md §2.3, §3.1`): where the store
//! persists on disk, and the single wall-clock read the feature needs.
//!
//! All the recent-list *logic* lives in the GPUI-free [`freecell_core::recent`]
//! (`RecentList`, dedupe/cap/prune, display-row building, formatters). This module is the thin
//! app-only glue that `freecell-core` can't own: resolving the per-user data directory (via the
//! `dirs` crate) and turning the system clock into Unix seconds. Keeping the clock read here —
//! never in `freecell-core` — is what lets the core stay a pure function of injected `now`
//! values (`architecture.md §3.1`).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Names a folder to keep the recent-files list in, in place of the user's profile. For tests
/// that start the program: they must not write test files into the list of the person at the
/// computer.
const DATA_DIR_VARIABLE: &str = "FREECELL_DATA_DIR";

/// The on-disk recent-files store: `<data_dir>/FreeCell/recents.json`, or `None` when no
/// per-user data directory resolves (a headless environment with no `HOME`). With `None` the
/// list is kept in memory only — never an error, never a dialog (`functional_spec.md §1.5`).
///
/// - macOS: `~/Library/Application Support/FreeCell/recents.json`
/// - Linux: `${XDG_DATA_HOME:-~/.local/share}/FreeCell/recents.json`
/// - Windows: `%APPDATA%\FreeCell\recents.json`
///
/// The portable program (`FreeCell-portable.exe`) keeps it there too: it is one file, and writes
/// nothing beside itself. Earlier builds of it kept the list in a `FreeCell-data` folder beside
/// the program; such a list is carried over here once (see [`carry_over_old_list`]).
pub fn recents_store_path() -> Option<PathBuf> {
    let store = data_file("recents.json");
    if let (Some(store), Some(old_dir)) = (&store, old_portable_data_dir()) {
        carry_over_old_list(&old_dir, store);
    }
    store
}

/// Where the program keeps a file of its own named `name`: in the folder of the recent-files
/// list (`<data_dir>/FreeCell/`, or the folder [`DATA_DIR_VARIABLE`] names). `None` when no
/// per-user data directory resolves.
pub fn data_file(name: &str) -> Option<PathBuf> {
    match std::env::var_os(DATA_DIR_VARIABLE) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir).join(name)),
        _ => dirs::data_dir().map(|dir| dir.join("FreeCell").join(name)),
    }
}

/// Where earlier builds of the portable program (its file name contains `portable`, any letter
/// case) kept what they wrote: a `FreeCell-data` folder beside the program. `None` for a program
/// of another name, or when the program's own path can't be resolved.
fn old_portable_data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_stem()?.to_string_lossy().to_lowercase();
    if !name.contains("portable") {
        return None;
    }
    Some(exe.parent()?.join("FreeCell-data"))
}

/// Moves the recent-files list of an earlier portable build from `old_dir` to `store`, then
/// removes `old_dir` if nothing else is in it. When `store` already holds a list, the one saved
/// later is kept. Nothing here is an error to show: when the old list can't be read or the new
/// place can't be written, the old folder stays as it is and the next start tries again.
fn carry_over_old_list(old_dir: &Path, store: &Path) {
    let old_store = old_dir.join("recents.json");
    if !old_store.is_file() {
        return;
    }
    fn saved(path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).and_then(|file| file.modified()).ok()
    }
    let old_is_wanted = match (saved(&old_store), saved(store)) {
        (_, None) => true,
        (Some(old), Some(new)) => old > new,
        (None, Some(_)) => false,
    };
    if old_is_wanted {
        let Some(folder) = store.parent() else {
            return;
        };
        if std::fs::create_dir_all(folder).is_err() || std::fs::copy(&old_store, store).is_err() {
            return;
        }
    }
    let _ = std::fs::remove_file(&old_store);
    // Fails, as it should, when the folder holds anything else.
    let _ = std::fs::remove_dir(old_dir);
}

/// The current time as Unix seconds — the **only** wall-clock read in the recents feature
/// (`architecture.md §3.1`: it must never live in `freecell-core`, so every time-dependent core
/// function takes `now` as an injected argument). A clock before the Unix epoch (which
/// `duration_since` reports as an error) degrades to `0`; the relative-time formatter then reads
/// such an entry as far in the past, which is harmless for a "recently opened" cache.
pub(crate) fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn the_list_of_an_earlier_portable_build_is_carried_over_and_its_folder_removed() {
        let dir = tempdir().unwrap();
        let old_dir = dir.path().join("FreeCell-data");
        fs::create_dir_all(&old_dir).unwrap();
        fs::write(old_dir.join("recents.json"), "old list").unwrap();
        let store = dir.path().join("profile").join("FreeCell").join("recents.json");

        carry_over_old_list(&old_dir, &store);

        assert_eq!(fs::read_to_string(&store).unwrap(), "old list");
        assert!(!old_dir.exists());
    }

    #[test]
    fn a_folder_that_holds_something_else_stays_without_its_list() {
        let dir = tempdir().unwrap();
        let old_dir = dir.path().join("FreeCell-data");
        fs::create_dir_all(&old_dir).unwrap();
        fs::write(old_dir.join("recents.json"), "old list").unwrap();
        fs::write(old_dir.join("kept.xlsx"), "a file of the user").unwrap();
        let store = dir.path().join("recents.json");

        carry_over_old_list(&old_dir, &store);

        assert_eq!(fs::read_to_string(&store).unwrap(), "old list");
        assert!(!old_dir.join("recents.json").exists());
        assert!(old_dir.join("kept.xlsx").exists());
    }

    #[test]
    fn nothing_happens_without_an_old_list() {
        let dir = tempdir().unwrap();
        let store = dir.path().join("recents.json");
        fs::write(&store, "list").unwrap();

        carry_over_old_list(&dir.path().join("FreeCell-data"), &store);

        assert_eq!(fs::read_to_string(&store).unwrap(), "list");
    }
}