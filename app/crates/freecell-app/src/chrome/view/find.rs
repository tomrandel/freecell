//! The find/replace bar (`functional_spec.md §4`, `ui_design.md §1`) — the bar itself, which
//! renders below the data row and pushes the grid down, plus match stepping, the two match
//! toggles, and replace/replace-all.
//!
//! The worker reply that drives the match set (`WorkerEvent::FindResults`) is routed by
//! [`super::shell`]'s `on_worker_event`; this module owns the query, the match cursor and the
//! bar itself.
//!
//! Moved verbatim out of the single-file `chrome/view.rs`
//! (`specs/projects/chrome-view-split`).

use super::*;

use crate::chrome::sidebar::close_button;

use freecell_core::find::MatchTexts;
use gpui::{uniform_list, ScrollStrategy};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};

/// The find/replace bar's two text fields' width (`ui_design.md §1`: ~220 px each).
const FIND_FIELD_W: f32 = 220.0;
/// The Find All list: the height of one row, how many rows are visible before the list scrolls,
/// the width of the address column, and the room kept free on the right for the scrollbar.
const FIND_LIST_ROW_H: f32 = 24.0;
const FIND_LIST_MAX_ROWS: usize = 8;
const FIND_LIST_ADDRESS_W: f32 = 84.0;
const FIND_LIST_SCROLLBAR_W: f32 = 16.0;
/// The tint under the pointer in the Find All list (the current match uses the completion
/// list's highlight).
const FIND_LIST_HOVER_BG: u32 = 0xF0F0F0;
/// The match counter's min width so "3 of 12" ↔ "No results" doesn't jitter the trailing group.
const FIND_COUNTER_MIN_W: f32 = 72.0;
/// Muted counter text (`ui_design.md §1`: "No results" in a muted color).
const FIND_COUNTER_MUTED: u32 = 0x777777;

impl ChromeView {
    /// The find/replace bar (`functional_spec.md §4.1`, `ui_design.md §1`) — rendered directly below
    /// the data row while [`find_open`](Self::find_open). Left→right: find field · replace field ·
    /// match-case + match-entire-cell toggles · divider · prev/next · counter · spacer · Replace +
    /// Replace All · dismiss. Escape (on the bar) closes it (mirrors the data row's Escape).
    pub(super) fn render_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_matches = !self.matches.is_empty();
        let has_current = self.match_idx.is_some();
        let can_replace = has_current && !self.degraded;
        let can_replace_all = has_matches && !self.degraded;

        // Counter (`ui_design.md §1`): a Replace All notice wins; else empty for an empty find field,
        // "No results" (muted) for a non-empty query with no matches, else "N of M".
        let find_query = self.find_input.read(cx).value().to_string();
        let (counter_text, counter_muted) = if let Some(n) = self.replaced_notice {
            (format!("Replaced {n}"), true)
        } else if find_query.is_empty() {
            (String::new(), false)
        } else if !has_matches {
            ("No results".to_string(), true)
        } else {
            let pos = self.match_idx.map(|i| i + 1).unwrap_or(0);
            (format!("{pos} of {}", self.matches.len()), false)
        };

        // A small ghost toggle (`Aa` / match-entire-cell), pressed = on.
        let toggle =
            |id: &'static str,
             label: &'static str,
             tooltip: &'static str,
             on: bool,
             cx: &mut Context<Self>,
             handler: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                Button::new(id)
                    .label(label)
                    .tooltip(tooltip)
                    .ghost()
                    .small()
                    .selected(on)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        handler(this, window, cx);
                    }))
            };

        div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .h(px(DATA_ROW_H))
            .px_2()
            .bg(rgb(CHROME_BG))
            .border_b_1()
            .border_color(rgb(HAIRLINE))
            .debug_selector(|| "find-bar".into())
            // Escape closes the bar and returns focus to the grid (`functional_spec.md §4.2`), the
            // same idiom as the data row's Escape.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_find(window, cx);
                }
            }))
            .child(
                div()
                    .w(px(FIND_FIELD_W))
                    .child(Input::new(&self.find_input).small()),
            )
            .child(
                div()
                    .w(px(FIND_FIELD_W))
                    .child(Input::new(&self.replace_input).small()),
            )
            .child(toggle(
                "find-match-case",
                "Aa",
                "Match case",
                self.match_case,
                cx,
                Self::toggle_match_case,
            ))
            .child(toggle(
                "find-whole-cell",
                "Whole cell",
                "Match entire cell",
                self.whole_cell,
                cx,
                Self::toggle_whole_cell,
            ))
            .child(action_divider())
            .child(
                Button::new("find-prev")
                    .icon(Icon::empty().path("icons/chevron-up.svg"))
                    .tooltip("Previous match (⇧⏎)")
                    .ghost()
                    .small()
                    .disabled(!has_matches)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.prev_match(window, cx);
                    })),
            )
            .child(
                Button::new("find-next")
                    .icon(Icon::empty().path("icons/chevron-down.svg"))
                    .tooltip("Next match (⏎)")
                    .ghost()
                    .small()
                    .disabled(!has_matches)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.next_match(window, cx);
                    })),
            )
            .child(
                div()
                    .min_w(px(FIND_COUNTER_MIN_W))
                    .text_size(px(13.0))
                    .text_color(rgb(if counter_muted {
                        FIND_COUNTER_MUTED
                    } else {
                        TEXT
                    }))
                    .child(counter_text),
            )
            .child(
                Button::new("find-all")
                    .label("Find All")
                    .tooltip("List every match")
                    .ghost()
                    .small()
                    .selected(self.find_all_open)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.toggle_find_all(window, cx);
                    })),
            )
            .child(div().flex_1())
            .child(
                Button::new("find-replace")
                    .label("Replace")
                    .tooltip("Replace this match")
                    .ghost()
                    .small()
                    .disabled(!can_replace)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.replace_current(window, cx);
                    })),
            )
            .child(
                Button::new("find-replace-all")
                    .label("Replace All")
                    .tooltip("Replace every match")
                    .ghost()
                    .small()
                    .disabled(!can_replace_all)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.replace_all(window, cx);
                    })),
            )
            .child(
                close_button(
                    "find-close",
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_find(window, cx);
                    }),
                )
                .tooltip("Close (Esc)"),
            )
    }

    /// The **Find All** list, shown under the find bar while its button is on: one row per match —
    /// the cell's address and its content — in sheet order. Clicking a row goes to that cell; the
    /// current match is highlighted and kept in view. Only the visible rows are built, so a query
    /// that matches most of a huge sheet costs the same as one that matches a handful.
    pub(super) fn render_find_all_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.matches.len();
        let rows = count.clamp(1, FIND_LIST_MAX_ROWS);
        let body = if count == 0 {
            let note = if self.find_input.read(cx).value().is_empty() {
                "Type in the Find box to list every match"
            } else {
                "No results"
            };
            div()
                .flex()
                .items_center()
                .h(px(FIND_LIST_ROW_H))
                .px_2()
                .text_size(px(13.0))
                .text_color(rgb(FIND_COUNTER_MUTED))
                .child(note)
                .into_any_element()
        } else {
            uniform_list(
                "find-all-rows",
                count,
                cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| this.render_find_all_row(index, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.find_list_scroll)
            .size_full()
            .into_any_element()
        };
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(rows as f32 * FIND_LIST_ROW_H + 1.0))
            .bg(rgb(ACTIVE_TAB_BG))
            .border_b_1()
            .border_color(rgb(HAIRLINE))
            .debug_selector(|| "find-all-list".into())
            .child(body)
            // The scrollbar sizes itself to its parent and draws along that parent's right
            // edge, so it gets a strip of its own on the right of the list.
            .children((count > FIND_LIST_MAX_ROWS).then(|| {
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(FIND_LIST_SCROLLBAR_W))
                    .flex()
                    .flex_col()
                    .child(
                        Scrollbar::vertical(&self.find_list_scroll)
                            .scrollbar_show(ScrollbarShow::Always),
                    )
            }))
    }

    /// One row of the Find All list: the address of match `index`, then its content.
    fn render_find_all_row(&self, index: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let address = self
            .matches
            .get(index)
            .map(|cell| cell.to_a1())
            .unwrap_or_default();
        // Right-to-left text gets its direction marks, as in the grid's cells.
        let text =
            freecell_core::bidi::for_display(self.match_texts.get(index).unwrap_or_default())
                .into_owned();
        div()
            .id(("find-all-row", index))
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .h(px(FIND_LIST_ROW_H))
            .pl_2()
            .pr(px(FIND_LIST_SCROLLBAR_W))
            .text_size(px(13.0))
            .text_color(rgb(TEXT))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(FIND_LIST_HOVER_BG)))
            .when(self.match_idx == Some(index), |row| {
                row.bg(rgb(AUTOCOMPLETE_HL_BG))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.go_to_match(index, window, cx);
            }))
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(FIND_LIST_ADDRESS_W))
                    .text_color(rgb(MUTED_TEXT))
                    .child(address),
            )
            .child(div().flex_1().min_w_0().truncate().child(text))
            .into_any_element()
    }

    // ---- Find / replace behavior (`functional_spec.md §4`) --------------------------------

    /// Show or hide the Find All list. Showing it asks the worker again, this time for the
    /// matches together with their text; hiding it lets the text go.
    pub fn toggle_find_all(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.find_all_open = !self.find_all_open;
        self.match_texts = MatchTexts::default();
        if self.find_all_open {
            self.recompute_matches(cx);
        }
        cx.notify();
    }

    /// Whether the Find All list is switched on (tests).
    pub fn find_all_is_open(&self) -> bool {
        self.find_all_open
    }

    /// Make match `index` the current one (a click on its row in the Find All list): select the
    /// cell and scroll the grid to it.
    fn go_to_match(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.matches.len() {
            return;
        }
        self.replaced_notice = None;
        self.match_idx = Some(index);
        self.select_current_match(window, cx);
        // Hand the keyboard to the grid: after picking a row the next thing typed belongs to the
        // cell it points at, not to the Find box (Ctrl+F goes back to the box).
        self.grid.emit(ChromeGridRequest::FocusGrid, window, cx);
        cx.notify();
    }

    /// A find reply arrived: take the new match set (and, for a Find All reply, the text of each
    /// match), make the first match at or after the selection the current one and go to it.
    pub(super) fn apply_find_results(
        &mut self,
        matches: Vec<CellRef>,
        texts: MatchTexts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.matches = matches;
        // Texts only ever belong to the match set they arrived with; a reply that carries none
        // (or one that arrives after the list was closed) leaves the list without text.
        self.match_texts = if self.find_all_open {
            texts
        } else {
            MatchTexts::default()
        };
        self.match_idx = self.first_match_from_selection();
        self.select_current_match(window, cx);
        self.keep_current_match_in_list();
        cx.notify();
    }

    /// Scroll the Find All list so the current match's row is visible.
    fn keep_current_match_in_list(&self) {
        if let (true, Some(index)) = (self.find_all_open, self.match_idx) {
            self.find_list_scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }

    /// Toggle the find bar open/closed (the action-row search button, which renders as a toggle).
    /// The ⌘F shortcut deliberately does **not** go through here — see [`show_find`](Self::show_find)
    /// and `functional_spec.md §4.2`.
    pub fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_open {
            self.close_find(window, cx);
        } else {
            self.open_find(window, cx);
        }
    }

    /// The find shortcut (⌘F / Ctrl-F, Edit ▸ Find…): **always** shows the find bar and never
    /// dismisses it (`functional_spec.md §4.2`). Pressing it again while the bar is open keeps it
    /// open, pulls focus back to the find field (it may have drifted to the grid), and selects the
    /// existing query so the next keystroke replaces it — the standard browser/editor behavior.
    /// Dismissing stays on Esc / the bar's close button.
    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_open {
            self.open_find(window, cx);
            return;
        }
        // Already open: re-focus + re-select only. Deliberately no `recompute_matches` — the match
        // set is already live, and re-running it would yank the grid selection to the first match
        // under the user. The Replace All notice is cleared like every other find entry point, so
        // the counter goes back to the live "n of m" for the query about to be retyped.
        self.replaced_notice = None;
        let field = self.focus_find_field(window, cx);
        if !self.find_query(cx).is_empty() {
            // The bar is already painted, so its field is in the rendered dispatch tree and a
            // `defer` (end of this update, once entity leases release) suffices — a full frame
            // sooner than `on_next_frame`. That head start matters here: ⌘F on an open bar is
            // immediately followed by typing, and a keystroke that beat the selection would append
            // to the old query instead of replacing it.
            window.defer(cx, Self::select_find_query(field));
        }
        cx.notify();
    }

    /// Open the bar and focus the find field, retaining any prior find/replace text
    /// (`functional_spec.md §4.2`). A recompute picks up retained text so the counter is live on open.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = true;
        self.replaced_notice = None;
        let field = self.focus_find_field(window, cx);
        if !self.find_query(cx).is_empty() {
            // The bar is opening *this* update, so its field is not in the rendered dispatch tree
            // yet and the dispatch must wait for the paint — a `defer` runs before the repaint and
            // would fizzle.
            window.on_next_frame(Self::select_find_query(field));
        }
        self.recompute_matches(cx);
        cx.notify();
    }

    /// Focus the find field, handing back its focus handle for [`Self::select_find_query`].
    fn focus_find_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
        self.find_input
            .update(cx, |input, cx| input.focus(window, cx));
        self.find_input.read(cx).focus_handle(cx)
    }

    /// Selects the whole find query so the next keystroke replaces it (`functional_spec.md §4.2`).
    /// Returned as a callback rather than run inline because `SelectAll` travels the **rendered**
    /// frame's dispatch tree — the caller schedules it for whenever `field` is painted.
    fn select_find_query(field: FocusHandle) -> impl FnOnce(&mut Window, &mut App) {
        move |window, cx| field.dispatch_action(&gpui_component::input::SelectAll, window, cx)
    }

    /// Close the bar, clear the transient match state, and return focus to the grid; the
    /// find/replace **text** is retained for the next open (`functional_spec.md §4.2`).
    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_open {
            return;
        }
        self.find_open = false;
        self.matches.clear();
        self.match_texts = MatchTexts::default();
        self.match_idx = None;
        self.replaced_notice = None;
        self.pending_replace_all = false;
        self.grid.emit(ChromeGridRequest::FocusGrid, window, cx);
        cx.notify();
    }

    /// Whether the find bar is open (window action-handler / tests).
    pub fn find_is_open(&self) -> bool {
        self.find_open
    }

    /// The current find-field text.
    fn find_query(&self, cx: &Context<Self>) -> String {
        self.find_input.read(cx).value().to_string()
    }

    /// Send a `Find` for the current query + toggles (results arrive via `FindResults`). An empty
    /// query clears the local match state (no worker round-trip).
    pub(super) fn recompute_matches(&mut self, cx: &mut Context<Self>) {
        let query = self.find_query(cx);
        if query.is_empty() {
            self.matches.clear();
            self.match_texts = MatchTexts::default();
            self.match_idx = None;
            cx.notify();
            return;
        }
        // With the Find All list showing, ask for the text of the matches too.
        self.client.send(if self.find_all_open {
            Command::FindAll {
                sheet: self.active_sheet,
                query,
                match_case: self.match_case,
                whole_cell: self.whole_cell,
            }
        } else {
            Command::Find {
                sheet: self.active_sheet,
                query,
                match_case: self.match_case,
                whole_cell: self.whole_cell,
            }
        });
    }

    /// Re-scope an **open** find bar to the (already-updated) active sheet: reset the match cursor and
    /// re-send `Find` for the new sheet (`functional_spec.md §4.5`). Called from the sheet-switch
    /// entry points after `active_sheet` changes.
    pub(super) fn rescope_find_if_open(&mut self, cx: &mut Context<Self>) {
        if !self.find_open {
            return;
        }
        self.match_idx = None;
        self.matches.clear();
        self.match_texts = MatchTexts::default();
        self.replaced_notice = None;
        self.recompute_matches(cx);
    }

    /// The `CellRef` of the current match, if any.
    fn current_match_cell(&self) -> Option<CellRef> {
        self.match_idx.and_then(|i| self.matches.get(i).copied())
    }

    /// The index of the first match at or after the current selection (row-major), wrapping to the
    /// first match — so opening / recomputing lands on the nearest match ahead of the cursor.
    pub(super) fn first_match_from_selection(&self) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let key = (self.selection.active.row, self.selection.active.col);
        let idx = self
            .matches
            .iter()
            .position(|c| (c.row, c.col) >= key)
            .unwrap_or(0);
        Some(idx)
    }

    /// Advance to the next match, wrapping around (`functional_spec.md §4.3`).
    fn next_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.matches.is_empty() {
            return;
        }
        self.replaced_notice = None;
        let n = self.matches.len();
        let i = self.match_idx.map(|i| (i + 1) % n).unwrap_or(0);
        self.match_idx = Some(i);
        self.select_current_match(window, cx);
        self.keep_current_match_in_list();
        cx.notify();
    }

    /// Retreat to the previous match, wrapping around (`functional_spec.md §4.3`).
    fn prev_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.matches.is_empty() {
            return;
        }
        self.replaced_notice = None;
        let n = self.matches.len();
        let i = self.match_idx.map(|i| (i + n - 1) % n).unwrap_or(n - 1);
        self.match_idx = Some(i);
        self.select_current_match(window, cx);
        self.keep_current_match_in_list();
        cx.notify();
    }

    /// Select + scroll the current match into view (the find field keeps focus).
    pub(super) fn select_current_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cell) = self.current_match_cell() {
            // grid.md invariant: commit any pending data-row edit BEFORE emitting the deferred
            // reveal — otherwise the deferred `SelectAndReveal` would drive `on_selection_changed`
            // while the field is Editing. A cap-rejected edit blocks navigation (keep editing).
            if !self.on_edit_commit_requested(window, cx) {
                return;
            }
            self.grid
                .emit(ChromeGridRequest::SelectAndReveal(cell), window, cx);
        }
    }

    /// Toggle match-case and recompute matches.
    fn toggle_match_case(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.match_case = !self.match_case;
        self.replaced_notice = None;
        self.recompute_matches(cx);
        cx.notify();
    }

    /// Toggle match-entire-cell and recompute matches.
    fn toggle_whole_cell(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.whole_cell = !self.whole_cell;
        self.replaced_notice = None;
        self.recompute_matches(cx);
        cx.notify();
    }

    /// Replace the current match (`Command::ReplaceOne`, `functional_spec.md §4.4`): the worker
    /// recomputes the replacement from fresh content and commits it; a follow-up `ReplacedCount`
    /// re-runs `Find` so the cursor advances past the (now-changed) cell.
    fn replace_current(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.degraded {
            return;
        }
        let Some(cell) = self.current_match_cell() else {
            return;
        };
        let query = self.find_query(cx);
        if query.is_empty() {
            return;
        }
        let replacement = self.replace_input.read(cx).value().to_string();
        self.client.send(Command::ReplaceOne {
            sheet: self.active_sheet,
            cell,
            query,
            replacement,
            match_case: self.match_case,
            whole_cell: self.whole_cell,
        });
    }

    /// Replace every match (`Command::ReplaceAll`, `functional_spec.md §4.4`); the `ReplacedCount`
    /// reply shows "Replaced N" and re-runs `Find`.
    fn replace_all(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.degraded || self.matches.is_empty() {
            return;
        }
        let query = self.find_query(cx);
        if query.is_empty() {
            return;
        }
        let replacement = self.replace_input.read(cx).value().to_string();
        self.pending_replace_all = true;
        self.client.send(Command::ReplaceAll {
            sheet: self.active_sheet,
            query,
            replacement,
            match_case: self.match_case,
            whole_cell: self.whole_cell,
        });
    }

    /// The find field emitted an event: typing recomputes matches; Enter / Shift+Enter step
    /// next / prev (`ui_design.md §1`).
    pub(super) fn on_find_input_event(
        &mut self,
        _input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.replaced_notice = None;
                self.recompute_matches(cx);
                cx.notify();
            }
            InputEvent::PressEnter { shift, .. } => {
                if *shift {
                    self.prev_match(window, cx);
                } else {
                    self.next_match(window, cx);
                }
            }
            _ => {}
        }
    }

    /// The replace field emitted an event: Enter replaces the current match.
    pub(super) fn on_replace_input_event(
        &mut self,
        _input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let InputEvent::PressEnter { .. } = event {
            self.replace_current(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::view::test_support::*;
    use crate::chrome::RecordingClient;
    use gpui::TestAppContext;

    // ---- Find / replace bar (`functional_spec.md §4`) -------------------------------------

    /// The find-bar's `Find` commands sent since the last drain.
    fn find_cmds(client: &RecordingClient) -> Vec<Command> {
        client
            .take_commands()
            .into_iter()
            .filter(|c| matches!(c, Command::Find { .. }))
            .collect()
    }

    #[gpui::test]
    fn find_button_opens_focuses_and_closes_find(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        // Action-row search button → toggle_find opens the bar.
        upd(&h, cx, |c, window, cx| c.toggle_find(window, cx));
        assert!(upd(&h, cx, |c, _w, _cx| c.find_is_open()));
        // Type retained across close/reopen (`functional_spec.md §4.2`).
        upd(&h, cx, |c, window, cx| {
            c.test_find_type("hello", window, cx)
        });
        // Close returns focus to the grid and keeps the text.
        upd(&h, cx, |c, window, cx| c.toggle_find(window, cx));
        assert!(!upd(&h, cx, |c, _w, _cx| c.find_is_open()));
        assert!(h
            .grid_requests
            .borrow()
            .iter()
            .any(|r| matches!(r, ChromeGridRequest::FocusGrid)));
        upd(&h, cx, |c, window, cx| c.toggle_find(window, cx));
        assert_eq!(
            upd(&h, cx, |c, _w, cx| c.find_field_text(cx)),
            "hello",
            "find text is retained for the next open"
        );
    }

    #[gpui::test]
    fn open_find_selects_existing_text(cx: &mut TestAppContext) {
        // §4.2: opening with retained text selects it. `open_find` schedules a `SelectAll` dispatch to
        // the focused field on the next paint (the field must be in the rendered dispatch tree first).
        // The unit-test harness does not auto-draw on notify, so `on_next_frame` can't fire here (it
        // does in the real event loop); this instead drives the exact same dispatch `open_find` uses
        // — `SelectAll` on the focused field — and asserts the whole value is selected, verifying the
        // mechanism the on-open scheduling relies on.
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("foo", window, cx); // caret ends at 3..3
        });
        let mut vcx = gpui::VisualTestContext::from_window(h.window.into(), cx);
        vcx.run_until_parked(); // paint the open bar so the focused field is in the dispatch tree
        vcx.dispatch_action(gpui_component::input::SelectAll);
        let range = h
            .window
            .update(&mut vcx, |_root, _window, cx| {
                h.chrome.read(cx).find_selection(cx)
            })
            .unwrap();
        assert_eq!(
            range,
            0..3,
            "SelectAll on the focused find field selects the whole value"
        );
    }

    #[gpui::test]
    fn typing_in_find_sends_find_command(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| c.toggle_find(window, cx));
        h.client.take_commands(); // drop the open-time (empty-query) no-op
        upd(&h, cx, |c, window, cx| c.test_find_type("abc", window, cx));
        let cmds = find_cmds(&h.client);
        assert!(
            matches!(
                cmds.as_slice(),
                [Command::Find { query, match_case: false, whole_cell: false, .. }] if query == "abc"
            ),
            "got {cmds:?}"
        );
    }

    #[gpui::test]
    fn find_results_set_counter_and_reveal_first(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
        });
        h.grid_requests.borrow_mut().clear();
        upd(&h, cx, |c, window, cx| {
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(2, 1)],
                },
                window,
                cx,
            )
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.matches.len()), 2);
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(0));
        // The first match (row-major, at/after A1) is selected + revealed.
        assert!(h
            .grid_requests
            .borrow()
            .iter()
            .any(|r| matches!(r, ChromeGridRequest::SelectAndReveal(c) if *c == cell(0, 0))));
    }

    #[gpui::test]
    fn next_prev_wrap_around(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(1, 0)],
                },
                window,
                cx,
            );
        });
        // idx starts at 0; next → 1; next wraps → 0; prev wraps → 1.
        upd(&h, cx, |c, window, cx| c.next_match(window, cx));
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(1));
        upd(&h, cx, |c, window, cx| c.next_match(window, cx));
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(0));
        upd(&h, cx, |c, window, cx| c.prev_match(window, cx));
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(1));
    }

    #[gpui::test]
    fn find_navigate_while_editing_commits_pending_edit(cx: &mut TestAppContext) {
        // Rapid-edit crash regression (`components/grid.md`): navigating find matches while the
        // formula bar is mid-edit must commit the pending edit first (before emitting the deferred
        // `SelectAndReveal`), so its consumer never drives `on_selection_changed` while Editing.
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.on_selection_changed(SelectionModel::single(cell(0, 0)), window, cx);
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(1, 0)],
                },
                window,
                cx,
            );
        });
        // Start a pending edit AFTER results exist, then navigate to the next match.
        upd(&h, cx, |c, window, cx| c.test_type("=1+1", window, cx));
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.data_mode()), FieldMode::Editing);
        h.client.take_commands();
        h.grid_requests.borrow_mut().clear();
        upd(&h, cx, |c, window, cx| c.next_match(window, cx));
        // The edit committed (not lost) and the field left Editing before the reveal was emitted.
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.data_mode()), FieldMode::Idle);
        let cmds = h.client.take_commands();
        assert!(
            cmds.iter().any(|c| matches!(
                c,
                Command::SetCellInput { cell: cc, input, .. } if *cc == cell(0, 0) && input == "=1+1"
            )),
            "find-navigate must commit the pending edit, got {cmds:?}"
        );
        assert!(
            h.grid_requests
                .borrow()
                .iter()
                .any(|r| matches!(r, ChromeGridRequest::SelectAndReveal(_))),
            "a committed edit still navigates to the match"
        );
    }

    #[gpui::test]
    fn enter_and_shift_enter_step_matches(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(1, 0)],
                },
                window,
                cx,
            );
        });
        upd(&h, cx, |c, window, cx| {
            c.test_find_press_enter(false, window, cx)
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(1));
        upd(&h, cx, |c, window, cx| {
            c.test_find_press_enter(true, window, cx)
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(0));
    }

    #[gpui::test]
    fn toggles_flip_and_resend_find(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("q", window, cx);
        });
        h.client.take_commands();
        upd(&h, cx, |c, window, cx| c.toggle_match_case(window, cx));
        assert!(upd(&h, cx, |c, _w, _cx| c.match_case));
        let cmds = find_cmds(&h.client);
        assert!(
            matches!(
                cmds.as_slice(),
                [Command::Find {
                    match_case: true,
                    ..
                }]
            ),
            "toggling case re-sends Find with the new flag, got {cmds:?}"
        );
        upd(&h, cx, |c, window, cx| c.toggle_whole_cell(window, cx));
        assert!(upd(&h, cx, |c, _w, _cx| c.whole_cell));
        let cmds = find_cmds(&h.client);
        assert!(matches!(
            cmds.as_slice(),
            [Command::Find {
                whole_cell: true,
                ..
            }]
        ));
    }

    #[gpui::test]
    fn replace_current_sends_replace_one(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("foo", window, cx);
            c.test_replace_type("bar", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(3, 2)],
                },
                window,
                cx,
            );
        });
        h.client.take_commands();
        upd(&h, cx, |c, window, cx| c.replace_current(window, cx));
        let cmds = h.client.take_commands();
        assert!(
            matches!(
                cmds.as_slice(),
                [Command::ReplaceOne { cell: cc, query, replacement, .. }]
                    if *cc == cell(3, 2) && query == "foo" && replacement == "bar"
            ),
            "got {cmds:?}"
        );
    }

    #[gpui::test]
    fn replace_all_sends_command_and_shows_count(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("foo", window, cx);
            c.test_replace_type("bar", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(1, 0)],
                },
                window,
                cx,
            );
        });
        h.client.take_commands();
        upd(&h, cx, |c, window, cx| c.replace_all(window, cx));
        assert!(
            h.client
                .take_commands()
                .iter()
                .any(|c| matches!(c, Command::ReplaceAll { query, replacement, .. } if query == "foo" && replacement == "bar")),
            "Replace All sends a ReplaceAll command"
        );
        // The reply shows "Replaced N".
        upd(&h, cx, |c, window, cx| {
            c.on_worker_event(WorkerEvent::ReplacedCount { n: 5 }, window, cx)
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.replaced_notice), Some(5));
    }

    #[gpui::test]
    fn no_matches_yields_no_current_match(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("zzz", window, cx);
            c.on_worker_event(WorkerEvent::FindResults { matches: vec![] }, window, cx);
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), None);
        // Replace / next / prev are inert with no matches.
        upd(&h, cx, |c, window, cx| c.replace_current(window, cx));
        upd(&h, cx, |c, window, cx| c.next_match(window, cx));
        assert!(!h
            .client
            .take_commands()
            .iter()
            .any(|c| matches!(c, Command::ReplaceOne { .. })));
    }

    #[gpui::test]
    fn find_all_asks_for_texts_lists_them_and_jumps_on_click(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
        });
        h.client.take_commands();
        // Switching the list on asks again, this time for the matches with their text.
        upd(&h, cx, |c, window, cx| c.toggle_find_all(window, cx));
        assert!(upd(&h, cx, |c, _w, _cx| c.find_all_is_open()));
        let cmds = h.client.take_commands();
        assert!(
            matches!(cmds.as_slice(), [Command::FindAll { query, .. }] if query == "x"),
            "got {cmds:?}"
        );
        let mut texts = MatchTexts::default();
        texts.push("x1");
        texts.push("x2");
        upd(&h, cx, |c, window, cx| {
            c.on_worker_event(
                WorkerEvent::FindAllResults {
                    matches: vec![cell(0, 0), cell(4, 1)],
                    texts,
                },
                window,
                cx,
            )
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.matches.len()), 2);
        assert_eq!(
            upd(&h, cx, |c, _w, _cx| c.match_texts.get(1).map(str::to_string)),
            Some("x2".to_string())
        );
        // A click on the second row makes it the current match and goes to its cell.
        h.grid_requests.borrow_mut().clear();
        upd(&h, cx, |c, window, cx| c.go_to_match(1, window, cx));
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), Some(1));
        assert!(h
            .grid_requests
            .borrow()
            .iter()
            .any(|r| matches!(r, ChromeGridRequest::SelectAndReveal(c) if *c == cell(4, 1))));
        // Switching the list off lets the texts go; typing then sends the plain find again.
        upd(&h, cx, |c, window, cx| c.toggle_find_all(window, cx));
        assert!(upd(&h, cx, |c, _w, _cx| c.match_texts.is_empty()));
        h.client.take_commands();
        upd(&h, cx, |c, window, cx| c.test_find_type("xy", window, cx));
        assert_eq!(find_cmds(&h.client).len(), 1);
    }

    #[gpui::test]
    fn sheet_switch_rescopes_open_find(cx: &mut TestAppContext) {
        let h = build(
            cx,
            vec![
                SheetTab::new(SheetId(0), "Sheet1"),
                SheetTab::new(SheetId(1), "Sheet2"),
            ],
            SheetId(0),
        );
        upd(&h, cx, |c, window, cx| {
            c.toggle_find(window, cx);
            c.test_find_type("x", window, cx);
            c.on_worker_event(
                WorkerEvent::FindResults {
                    matches: vec![cell(0, 0), cell(1, 0)],
                },
                window,
                cx,
            );
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.matches.len()), 2);
        h.client.take_commands();
        // Switch sheets — the open bar re-scopes: cursor resets + a fresh Find for the new sheet.
        upd(&h, cx, |c, window, cx| {
            c.select_sheet(SheetId(1), window, cx)
        });
        assert_eq!(upd(&h, cx, |c, _w, _cx| c.match_idx), None);
        let cmds = find_cmds(&h.client);
        assert!(
            matches!(
                cmds.as_slice(),
                [Command::Find {
                    sheet: SheetId(1),
                    ..
                }]
            ),
            "re-scopes Find to the new sheet, got {cmds:?}"
        );
    }

    /// ⌘F is an *open*, never a toggle: pressing it again while the bar is open must leave it open
    /// (the reported bug — "⌘F, type" silently dismissed the bar and typed into a cell), must not
    /// hand focus back to the grid or re-run the search, and — like every other find entry point —
    /// must drop a stale "Replaced N" notice so the counter returns to the live "n of m".
    #[gpui::test]
    fn cmd_f_never_closes_open_find(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        upd(&h, cx, |c, window, cx| {
            c.show_find(window, cx);
            c.test_find_type("hello", window, cx);
            c.on_worker_event(WorkerEvent::ReplacedCount { n: 5 }, window, cx);
        });
        h.grid_requests.borrow_mut().clear();
        h.client.take_commands();

        upd(&h, cx, |c, window, cx| c.show_find(window, cx));

        assert!(
            upd(&h, cx, |c, _w, _cx| c.find_is_open()),
            "⌘F on an open find bar keeps it open"
        );
        assert_eq!(
            upd(&h, cx, |c, _w, cx| c.find_field_text(cx)),
            "hello",
            "the existing query survives"
        );
        assert!(
            !h.grid_requests
                .borrow()
                .iter()
                .any(|r| matches!(r, ChromeGridRequest::FocusGrid)),
            "focus must stay in the find bar, not return to the grid"
        );
        assert!(
            find_cmds(&h.client).is_empty(),
            "re-showing must not re-run the search (it would yank the grid selection)"
        );
        assert_eq!(
            upd(&h, cx, |c, _w, _cx| c.replaced_notice),
            None,
            "the stale Replace All notice is cleared"
        );
    }

    /// Drives the real "bar already open, ⌘F pressed again" flow with actual paints, so `show_find`'s
    /// deferred `SelectAll` genuinely lands: seeds `query`, paints, optionally moves focus off the bar
    /// (modelling the grid holding it), then fires ⌘F. Returns the find field's resulting selection
    /// range plus whether the field ended up focused.
    fn cmd_f_on_open_bar(
        h: &Harness,
        cx: &mut TestAppContext,
        query: &str,
        focus_grid_first: bool,
    ) -> (std::ops::Range<usize>, bool) {
        upd(h, cx, |c, window, cx| {
            c.show_find(window, cx);
            c.test_find_type(query, window, cx); // caret ends collapsed at the end
        });
        let mut vcx = gpui::VisualTestContext::from_window(h.window.into(), cx);
        vcx.run_until_parked(); // paint the open bar so its field is in the dispatch tree
        let focused = h
            .window
            .update(&mut vcx, |_root, window, cx| {
                h.chrome.update(cx, |c, cx| {
                    if focus_grid_first {
                        let grid_focus = cx.focus_handle();
                        window.focus(&grid_focus, cx);
                    }
                    c.show_find(window, cx);
                    c.find_input.read(cx).focus_handle(cx).is_focused(window)
                })
            })
            .unwrap();
        vcx.run_until_parked(); // the deferred SelectAll lands here
        let range = h
            .window
            .update(&mut vcx, |_root, _window, cx| {
                h.chrome.read(cx).find_selection(cx)
            })
            .unwrap();
        (range, focused)
    }

    /// The exact reported workflow: the bar is open but focus has drifted to the grid, the user hits
    /// ⌘F and types. The bar must stay open, focus must come back to the find field, and the whole
    /// existing query must be selected so the keystrokes start a new search instead of a cell edit.
    #[gpui::test]
    fn cmd_f_from_grid_refocuses_and_selects_query(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        let (range, focused) = cmd_f_on_open_bar(&h, cx, "hello", true);
        assert!(
            upd(&h, cx, |c, _w, _cx| c.find_is_open()),
            "⌘F must not dismiss the bar"
        );
        assert!(
            focused,
            "⌘F must return keyboard focus to the find field so the next keystroke searches"
        );
        assert_eq!(range, 0..5, "the whole existing query is selected");
    }

    /// The same re-selection when focus never left the find field (⌘F pressed twice in a row).
    #[gpui::test]
    fn cmd_f_reselects_query_when_field_already_focused(cx: &mut TestAppContext) {
        let h = one_sheet(cx);
        let (range, focused) = cmd_f_on_open_bar(&h, cx, "foo", false);
        assert!(focused, "the find field keeps focus");
        assert_eq!(range, 0..3, "the whole existing query is re-selected");
    }
}
