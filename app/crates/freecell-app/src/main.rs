// Windows: a *release* build must open only the app window — not a console/terminal window
// alongside it. Linking the GUI ("windows") subsystem instead of the default console subsystem
// stops the OS from allocating a console for the process (the reported Windows launch issue).
// Debug builds keep the console subsystem so `cargo run` still shows the tracing/log output on a
// terminal. The attribute is Windows-only and a no-op on macOS/Linux, so it is safe to leave in.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

//! FreeCell application entry point (`components/app_shell.md §Structure`,
//! `functional_spec.md §2`).
//!
//! Phase 10 replaces the Phase-6 demo grid window with the real app shell: initialize
//! gpui-component + fonts, install the [`FreeCellApp`] global (window registry, menus, key
//! bindings, action handlers), then show the welcome window — or open a `.xlsx` passed on the
//! command line. The document window's grid + chrome composition is wired in Phase 11; this
//! bin stays a thin bootstrap.
//!
//! The `--exit-after-ms` flag remains the Linux render-spike safety valve
//! (`architecture.md §9`, `DECISIONS_TO_REVIEW` Phase 1): quit deterministically off an
//! executor timer (not a paint-path deadline — headless under Xvfb `render` runs once).

use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, AsyncApp};
use gpui_platform::application;

use freecell_app::shell::{register_fonts, AppAssets, FreeCellApp};

// Windows: use mimalloc instead of the process heap. Opening a workbook is allocation-heavy (a
// few small heap blocks per cell while the sheet XML is parsed and the model is built), and the
// Windows process heap is markedly slower at that than mimalloc. Other platforms keep their
// system allocator.
#[cfg(target_os = "windows")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Tells mimalloc to hand freed memory back to Windows at once, not after a delay.
///
/// With the delay, the memory is handed back the next time the thread that freed it uses the
/// allocator. The threads that read a big workbook free tens of megabytes (the sheet's XML and
/// what it was parsed into) and then end or go idle, so that next time does not come: measured on
/// a 3.2 MB xlsx of 500,000 cells, the app rested at about 230 MB with the delay and at 145 MB
/// without it, and opened the file as fast.
#[cfg(target_os = "windows")]
fn release_freed_memory_at_once() {
    extern "C" {
        /// `mi_option_set` of the mimalloc that `libmimalloc-sys` builds and links.
        fn mi_option_set(option: std::ffi::c_int, value: std::ffi::c_long);
    }
    /// `mi_option_purge_delay` (milliseconds) in the `mi_option_t` of mimalloc 2.1 and of 3:
    /// the versions `Cargo.toml` holds this crate to.
    const MI_OPTION_PURGE_DELAY: std::ffi::c_int = 15;
    // SAFETY: `mi_option_set` only stores a number in the allocator's own table of options, and
    // may be called at any time from any thread.
    unsafe { mi_option_set(MI_OPTION_PURGE_DELAY, 0) };
}

/// Parses an optional `--exit-after-ms <n>` argument (the render-spike safety valve).
fn exit_after_ms() -> Option<u64> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--exit-after-ms")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
}

/// The first non-flag `.xlsx` / `.csv` path argument, if any (the Windows/Linux/CLI open path —
/// macOS Finder opens arrive as an Apple Event instead, wired via `shell::install_finder_open`,
/// xlsx-file-association project). A `.csv` routes to CSV import (`open_path` branches on the
/// extension, `functional_spec.md §2`).
fn open_arg() -> Option<PathBuf> {
    std::env::args().skip(1).find_map(|a| {
        if a.starts_with('-') {
            return None;
        }
        let lower = a.to_ascii_lowercase();
        (lower.ends_with(".xlsx") || lower.ends_with(".csv") || lower.ends_with(".xls"))
            .then(|| PathBuf::from(a))
    })
}

/// Default `tracing` filter, used only when `RUST_LOG` is unset.
///
/// `info` for the app, but the `gpui::svg_renderer` target is raised to `error` to silence two
/// benign startup `WARN`s: gpui core hard-codes Zed's own bundled font asset paths
/// (`fonts/ibm-plex-sans/…`, `fonts/lilex/…`) and tries to load them through our `AssetSource`
/// to build a font DB for `<text>` inside SVGs. FreeCell doesn't serve those paths and its icon
/// SVGs contain no `<text>`, so the loads fail harmlessly and that font DB is never used —
/// nothing renders wrong (functional_spec.md §1). An explicit `RUST_LOG` still overrides this,
/// so the warning can be re-enabled for debugging.
const DEFAULT_LOG_FILTER: &str = "info,gpui::svg_renderer=error";

fn main() {
    #[cfg(target_os = "windows")]
    release_freed_memory_at_once();

    // Logging setup per architecture.md §8 (tracing + env-filter). Best-effort init.
    // `try_from_default_env` reads `RUST_LOG`, so an explicit `RUST_LOG` still wins.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(DEFAULT_LOG_FILTER)),
        )
        .try_init();

    let exit_after = exit_after_ms();
    let open_path = open_arg();

    // The combined asset source: FreeCell's vendored action-bar icons composed over the
    // gpui-component bundle (`shell::assets`). The bundle still resolves `IconName::Loader`,
    // `ChevronDown`, etc. — see `AppAssets`.
    let app = application().with_assets(AppAssets);

    // macOS: a Finder open arrives as an Apple Event surfaced by `Application::on_open_urls` — a
    // method on the BUILDER (`Application`), NOT on `App`, so it must be registered here, before
    // `run` consumes `app` (inside `run` the closure only has the inner `App`, which has no such
    // method). The cx-less callback forwards the raw URL strings onto a channel; its receiver is
    // handed to the bridge task spawned inside `run` (`shell::install_finder_open`). Registering it
    // before `run` also means the handler is live before AppKit delivers any launch-time
    // `openURLs`, strengthening the no-welcome-flash guarantee (functional_spec.md §5.5).
    #[cfg(target_os = "macos")]
    let finder_open_rx = {
        let (tx, rx) = async_channel::unbounded::<Vec<String>>();
        // `try_send` on an unbounded channel only fails if the receiver was dropped (app shutting
        // down) — ignore. `on_open_urls` returns `&Self`; discard it so `app` stays owned for `run`.
        app.on_open_urls(move |urls| {
            let _ = tx.try_send(urls);
        });
        rx
    };

    // gpui's `QuitMode::Default` (set in `FreeCellApp::init`) keeps a macOS app alive after its
    // last window closes, so a Dock-icon click on the running app is the way back in — AppKit
    // delivers it as `applicationShouldHandleReopen:`, surfaced by gpui as
    // `Application::on_reopen` (a BUILDER method like `on_open_urls` above, so it must be
    // registered here, before `run` consumes `app`). gpui only invokes it when no window is
    // visible; `handle_dock_reopen` then reopens welcome (no windows at all) or brings the
    // existing — minimized — windows forward. Registered unconditionally (rather than
    // `cfg(target_os = "macos")`) so the wiring is compiled + type-checked by the Linux CI: the
    // gpui Linux/Windows platforms only *store* this callback, they never fire it.
    app.on_reopen(FreeCellApp::handle_dock_reopen);

    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        register_fonts(cx); // registers the bundled Inter faces + sets Inter as the UI font,
                            // before any window opens (best-effort; falls back to the default
                            // font on failure — see fonts.rs)
        cx.activate(true);

        FreeCellApp::init(cx);
        // Load the persisted recent-files list once, at startup (kept out of `init` so gpui
        // tests never read the real per-user data dir — architecture.md §3).
        FreeCellApp::load_recents(cx);
        // The remembered view choices (sheets right to left), read here for the same reason.
        freecell_app::shell::view_prefs::load();

        // Startup welcome-vs-open decision, split per platform (xlsx-file-association,
        // functional_spec.md §5.5, architecture.md §3.2). A CLI/argv path opens synchronously on
        // every platform.
        let opened_via_argv = match open_path {
            Some(path) => {
                FreeCellApp::open_path(&path, cx);
                true
            }
            None => false,
        };
        // macOS: a Finder open arrives as an Apple Event, not argv. The `on_open_urls` handler was
        // registered on the builder above; spawn the bridge task that owns its receiver and the
        // DEFERRED welcome decision (welcome is shown only after a launch-time open event is
        // drained — so a Finder cold-start never flashes welcome, §5.5). Full path, cfg-gated
        // inline, so no unused import lands on the non-macOS build.
        #[cfg(target_os = "macos")]
        freecell_app::shell::install_finder_open(cx, finder_open_rx, opened_via_argv);
        // Windows/Linux/CLI: the path (if any) already arrived via argv above, so decide welcome
        // synchronously as before.
        #[cfg(not(target_os = "macos"))]
        if !opened_via_argv {
            FreeCellApp::show_welcome(cx);
        }

        // Render-spike safety valve: quit after a real executor timer, independent of
        // rendering (a render-loop deadline does NOT fire headless under Xvfb).
        if let Some(ms) = exit_after {
            cx.spawn(async move |cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::DEFAULT_LOG_FILTER;
    use tracing_subscriber::EnvFilter;

    /// The default filter (used when `RUST_LOG` is unset) must raise the `gpui::svg_renderer`
    /// target above `WARN` so the two benign bundled-font load warnings never appear
    /// (functional_spec.md §1, architecture.md §1), and it must be a well-formed directive.
    #[test]
    fn default_log_filter_silences_svg_renderer_warning() {
        assert!(
            DEFAULT_LOG_FILTER.contains("gpui::svg_renderer=error"),
            "default filter must silence the gpui::svg_renderer WARN, got: {DEFAULT_LOG_FILTER}",
        );
        EnvFilter::builder()
            .parse(DEFAULT_LOG_FILTER)
            .expect("default log filter must be a valid EnvFilter directive");
    }
}
