//! The recent-files store's *app-layer* seams (`architecture.md §2.3, §3.1`): where the store
//! persists on disk, and the single wall-clock read the feature needs.
//!
//! All the recent-list *logic* lives in the GPUI-free [`freecell_core::recent`]
//! (`RecentList`, dedupe/cap/prune, display-row building, formatters). This module is the thin
//! app-only glue that `freecell-core` can't own: resolving the per-user data directory (via the
//! `dirs` crate) and turning the system clock into Unix seconds. Keeping the clock read here —
//! never in `freecell-core` — is what lets the core stay a pure function of injected `now`
//! values (`architecture.md §3.1`).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The on-disk recent-files store: `<data_dir>/FreeCell/recents.json`, or `None` when no
/// per-user data directory resolves (a headless environment with no `HOME`). With `None` the
/// list is kept in memory only — never an error, never a dialog (`functional_spec.md §1.5`).
///
/// - macOS: `~/Library/Application Support/FreeCell/recents.json`
/// - Linux: `${XDG_DATA_HOME:-~/.local/share}/FreeCell/recents.json`
///
/// In portable mode (see [`portable_data_dir`]) it is `<program folder>/FreeCell-data/recents.json`.
pub fn recents_store_path() -> Option<PathBuf> {
    if let Some(dir) = portable_data_dir() {
        return Some(dir.join("recents.json"));
    }
    dirs::data_dir().map(|dir| dir.join("FreeCell").join("recents.json"))
}

/// Portable mode: when the program file's own name contains `portable` (any letter case, e.g.
/// `FreeCell-portable.exe`), FreeCell keeps everything it writes in a `FreeCell-data` folder
/// beside the program instead of in the user's profile, so the program can be carried on a
/// USB stick or dropped on a machine without leaving files behind. `None` = normal mode (or
/// the program's own path can't be resolved). The folder is created on first write; if it
/// can't be (a read-only location), the callers already degrade to "keep it in memory".
pub fn portable_data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_stem()?.to_string_lossy().to_lowercase();
    if !name.contains("portable") {
        return None;
    }
    Some(exe.parent()?.join("FreeCell-data"))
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
