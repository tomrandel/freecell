//! The choices about the *view* that the program remembers from one start to the next — at
//! present one: whether sheets are shown **right to left**. They belong to the person at the
//! computer, not to a workbook, so they are kept beside the recent-files list
//! (`<data_dir>/FreeCell/view.json`, see [`recents::data_file`]) and never written into a file
//! that is opened or saved.
//!
//! The file is read once, by [`load`] at startup (`main.rs`). Without that call — every test —
//! nothing is read and nothing is ever written: the choice then lives in memory only.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use super::recents;

/// The name of the file, in the program's folder of the user's profile.
const FILE_NAME: &str = "view.json";
/// The one key of the file.
const RIGHT_TO_LEFT_KEY: &str = "right_to_left";

/// Whether sheets are shown right to left.
static RIGHT_TO_LEFT: AtomicBool = AtomicBool::new(false);
/// Where the choices are written. Unset until [`load`] has run; `None` inside when no per-user
/// data directory resolves.
static STORE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Reads the remembered choices, once, at startup. A missing or unreadable file means the
/// defaults; it is never an error to show.
pub fn load() {
    let store = recents::data_file(FILE_NAME);
    if let Some(text) = store
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
    {
        RIGHT_TO_LEFT.store(right_to_left_in(&text), Ordering::Relaxed);
    }
    let _ = STORE.set(store);
}

/// Whether sheets are shown right to left: what a new window starts with.
pub fn right_to_left() -> bool {
    RIGHT_TO_LEFT.load(Ordering::Relaxed)
}

/// Remembers whether sheets are shown right to left, for the windows opened from now on and for
/// the next start. Best-effort like the recent-files list: a failed write is logged, never shown.
pub fn set_right_to_left(on: bool) {
    if RIGHT_TO_LEFT.swap(on, Ordering::Relaxed) == on {
        return;
    }
    let Some(Some(path)) = STORE.get() else {
        return;
    };
    let written = match path.parent() {
        Some(folder) => std::fs::create_dir_all(folder),
        None => Ok(()),
    }
    .and_then(|()| std::fs::write(path, file_text(on)));
    if let Err(err) = written {
        tracing::warn!(
            error = %err,
            path = %path.display(),
            "failed to remember the view direction"
        );
    }
}

/// The text of the file for a choice.
fn file_text(right_to_left: bool) -> String {
    format!("{{\n  \"{RIGHT_TO_LEFT_KEY}\": {right_to_left}\n}}\n")
}

/// The choice a file's text holds: `true` only when the key is there with the value `true`.
/// Anything else — another value, a damaged file — is the default, left to right.
fn right_to_left_in(text: &str) -> bool {
    let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.contains(&format!("\"{RIGHT_TO_LEFT_KEY}\":true"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_text_reads_back() {
        assert!(right_to_left_in(&file_text(true)));
        assert!(!right_to_left_in(&file_text(false)));
    }

    #[test]
    fn anything_else_is_left_to_right() {
        for text in ["", "{}", "not json", "{\"right_to_left\": 1}", "{\"right_to_left\": \"true\"}"] {
            assert!(!right_to_left_in(text), "{text}");
        }
        assert!(right_to_left_in("{\"right_to_left\":true,\"other\":3}"));
    }
}
