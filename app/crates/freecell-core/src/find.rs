//! Pure find/replace predicates (`functional_spec.md §4.3–4.4`) — the case/whole-cell/substring
//! matching rules, GPUI-free and engine-free so the worker's used-range scan
//! ([`freecell_engine`]) and the chrome's tests share one authoritative implementation.
//!
//! **Match target = raw content** (`functional_spec.md §4.3`): the caller passes the cell's raw
//! content — the literal value for value cells, the **formula text** (`"=A1+A2"`) for formula
//! cells — so a match against a formula is a match against its text (Excel's "Look in: Formulas").
//! Replace edits that same raw content, so a replace inside a formula edits the formula text.
//!
//! Toggles: `match_case` off = case-insensitive; `whole_cell` off = substring.

/// Whether `content` matches `query` under the case / whole-cell rules
/// (`functional_spec.md §4.3`). An **empty** `query` never matches (an empty find field has no
/// matches, `§4.3`).
///
/// - `whole_cell` ⇒ the whole content must equal `query`; else a substring match.
/// - `match_case` off ⇒ case-insensitive; on ⇒ exact case.
pub fn cell_matches(content: &str, query: &str, match_case: bool, whole_cell: bool) -> bool {
    if query.is_empty() {
        return false;
    }
    let case_insensitive = !match_case;
    if whole_cell {
        str_eq(content, query, case_insensitive)
    } else {
        contains(content, query, case_insensitive)
    }
}

/// The text the **Find All** list shows beside each match's address: one entry per match, in the
/// same order as the match list, packed into a single buffer (one allocation for the text of
/// every match instead of one `String` each — a query that matches most of a huge sheet stays
/// cheap). Each entry is the cell's raw content cut to [`MatchTexts::MAX_CHARS`] characters, with
/// control characters (line breaks, tabs) shown as spaces so every entry is one line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchTexts {
    buf: String,
    /// The end offset of each entry in `buf` (an entry starts where the one before it ends).
    ends: Vec<u32>,
}

impl MatchTexts {
    /// The most characters kept per entry; longer content ends in `…`.
    pub const MAX_CHARS: usize = 120;

    /// An empty list with room for `entries` entries.
    pub fn with_capacity(entries: usize) -> Self {
        Self {
            buf: String::new(),
            ends: Vec::with_capacity(entries),
        }
    }

    /// Append the entry for the next match.
    pub fn push(&mut self, content: &str) {
        let start = self.buf.len();
        let mut chars = content.chars();
        for ch in chars.by_ref().take(Self::MAX_CHARS) {
            self.buf.push(if ch.is_control() { ' ' } else { ch });
        }
        if chars.next().is_some() {
            self.buf.push('…');
        }
        // Offsets are `u32`: past 4 GB of text (not reachable with real sheets) entries are empty.
        if self.buf.len() > u32::MAX as usize {
            self.buf.truncate(start);
        }
        self.ends.push(self.buf.len() as u32);
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The entry of match `index`, or `None` past the end.
    pub fn get(&self, index: usize) -> Option<&str> {
        let end = *self.ends.get(index)? as usize;
        let start = match index {
            0 => 0,
            _ => self.ends[index - 1] as usize,
        };
        self.buf.get(start..end)
    }
}

/// The replaced content when `content` matches `query`, or `None` when it does not match
/// (`functional_spec.md §4.4`). Whole-cell ⇒ the replacement *is* the whole new content; else
/// **every** occurrence of `query` is replaced (non-overlapping, left to right), preserving the
/// surrounding original text (including its case under a case-insensitive match).
pub fn replace_in_cell(
    content: &str,
    query: &str,
    replacement: &str,
    match_case: bool,
    whole_cell: bool,
) -> Option<String> {
    if !cell_matches(content, query, match_case, whole_cell) {
        return None;
    }
    if whole_cell {
        return Some(replacement.to_string());
    }
    let case_insensitive = !match_case;
    let chars: Vec<char> = content.chars().collect();
    let needle: Vec<char> = query.chars().collect();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    while i < chars.len() {
        if matches_at(&chars, i, &needle, case_insensitive) {
            out.push_str(replacement);
            i += needle.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    Some(out)
}

/// Case-(in)sensitive equality of two whole strings.
fn str_eq(a: &str, b: &str, case_insensitive: bool) -> bool {
    if !case_insensitive {
        return a == b;
    }
    let (mut ca, mut cb) = (a.chars(), b.chars());
    loop {
        match (ca.next(), cb.next()) {
            (Some(x), Some(y)) if chars_eq_ci(x, y) => continue,
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// Whether `needle` occurs anywhere in `haystack` (case-(in)sensitive). Compares char by char
/// from each char boundary, so a case-insensitive match never splits a multi-byte char, and
/// allocates nothing — this runs once per populated cell of the sheet on every find.
fn contains(haystack: &str, needle: &str, case_insensitive: bool) -> bool {
    if needle.is_empty() {
        return false;
    }
    if !case_insensitive {
        return haystack.contains(needle);
    }
    let mut rest = haystack;
    loop {
        let mut hay = rest.chars();
        if needle
            .chars()
            .all(|n| hay.next().is_some_and(|h| chars_eq_ci(h, n)))
        {
            return true;
        }
        let mut step = rest.chars();
        if step.next().is_none() {
            return false;
        }
        rest = step.as_str();
    }
}

/// Whether `needle` sits at char position `pos` of `hay` (case-(in)sensitive, char-by-char).
fn matches_at(hay: &[char], pos: usize, needle: &[char], case_insensitive: bool) -> bool {
    if pos + needle.len() > hay.len() {
        return false;
    }
    needle.iter().enumerate().all(|(k, &n)| {
        let h = hay[pos + k];
        if case_insensitive {
            chars_eq_ci(h, n)
        } else {
            h == n
        }
    })
}

/// Case-insensitive single-char equality. ASCII fast path; a Unicode fallback folds both chars to
/// lowercase (handles the common single→single mappings; multi-char foldings like `ß`→`ss` are not
/// matched — a rare edge in spreadsheet content, accepted).
fn chars_eq_ci(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() || b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    a.to_lowercase().eq(b.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_never_matches() {
        assert!(!cell_matches("anything", "", false, false));
        assert!(!cell_matches("", "", true, true));
    }

    #[test]
    fn substring_case_insensitive_by_default() {
        assert!(cell_matches("Hello World", "world", false, false));
        assert!(cell_matches("Hello World", "WORLD", false, false));
        assert!(!cell_matches("Hello World", "world", true, false)); // case-sensitive
        assert!(cell_matches("Hello World", "World", true, false));
    }

    #[test]
    fn whole_cell_requires_full_equality() {
        assert!(cell_matches("Total", "total", false, true));
        assert!(!cell_matches("Total sum", "total", false, true)); // substring is not whole-cell
        assert!(cell_matches("Total sum", "total", false, false)); // but matches as substring
        assert!(!cell_matches("Total", "total", true, true)); // case-sensitive whole-cell
    }

    #[test]
    fn matches_formula_text() {
        // The caller passes formula TEXT for a formula cell (Excel "Look in: Formulas").
        assert!(cell_matches("=A1+A2", "a1", false, false));
        assert!(cell_matches("=SUM(A1:A2)", "SUM", true, false));
        assert!(!cell_matches("=A1+A2", "B1", false, false));
    }

    #[test]
    fn replace_whole_cell_swaps_entire_content() {
        assert_eq!(
            replace_in_cell("Total", "total", "Sum", false, true).as_deref(),
            Some("Sum")
        );
        assert_eq!(
            replace_in_cell("Total sum", "total", "x", false, true),
            None
        );
    }

    #[test]
    fn replace_substring_replaces_every_occurrence() {
        assert_eq!(
            replace_in_cell("a-a-a", "a", "b", true, false).as_deref(),
            Some("b-b-b")
        );
        assert_eq!(
            replace_in_cell("foofoo", "foo", "bar", true, false).as_deref(),
            Some("barbar")
        );
    }

    #[test]
    fn replace_case_insensitive_preserves_surrounding_case() {
        // The matched substring is replaced verbatim with `replacement`; the untouched text keeps
        // its original case.
        assert_eq!(
            replace_in_cell("Hello WORLD hello", "hello", "Hi", false, false).as_deref(),
            Some("Hi WORLD Hi")
        );
    }

    #[test]
    fn replace_returns_none_when_no_match() {
        assert_eq!(replace_in_cell("abc", "z", "y", false, false), None);
        assert_eq!(replace_in_cell("abc", "", "y", false, false), None);
    }

    #[test]
    fn replace_edits_formula_text() {
        assert_eq!(
            replace_in_cell("=A1+A1", "A1", "B2", true, false).as_deref(),
            Some("=B2+B2")
        );
    }

    #[test]
    fn substring_found_at_start_middle_and_end() {
        for (content, query) in [
            ("abcdef", "abc"),
            ("abcdef", "cd"),
            ("abcdef", "DEF"),
            ("abcdef", "f"),
            ("abcdef", "abcdef"),
            ("aab", "ab"),
            ("סבון 500 מל", "500"),
            ("סבון 500 מל", "מל"),
            ("סבון 500 מל", "סבון"),
        ] {
            assert!(cell_matches(content, query, false, false), "{query} in {content}");
            assert!(
                cell_matches(content, &query.to_lowercase(), true, false),
                "{query} in {content}, exact case"
            );
        }
        for (content, query) in [("abcdef", "abcdefg"), ("abcdef", "ac"), ("", "a"), ("מל", "מלא")] {
            assert!(!cell_matches(content, query, false, false), "{query} in {content}");
            assert!(!cell_matches(content, query, true, false), "{query} in {content}");
        }
    }

    #[test]
    fn match_texts_pack_one_line_per_match() {
        let mut texts = MatchTexts::with_capacity(4);
        assert!(texts.is_empty());
        texts.push("0006");
        texts.push("");
        texts.push("סבון\n500\tמל");
        texts.push(&"x".repeat(MatchTexts::MAX_CHARS + 5));
        assert_eq!(texts.len(), 4);
        assert_eq!(texts.get(0), Some("0006"));
        assert_eq!(texts.get(1), Some(""));
        assert_eq!(texts.get(2), Some("סבון 500 מל"));
        let long = texts.get(3).unwrap();
        assert_eq!(long.chars().count(), MatchTexts::MAX_CHARS + 1);
        assert!(long.ends_with('…'));
        assert_eq!(texts.get(4), None);
        // Exactly the limit is kept whole.
        let mut exact = MatchTexts::default();
        exact.push(&"é".repeat(MatchTexts::MAX_CHARS));
        assert_eq!(exact.get(0), Some("é".repeat(MatchTexts::MAX_CHARS).as_str()));
    }

    #[test]
    fn unicode_substring_does_not_split_multibyte() {
        // café contains "é"; a case-insensitive search for "É" matches without byte slicing.
        assert!(cell_matches("café", "É", false, false));
        assert_eq!(
            replace_in_cell("café au lait", "É", "e", false, false).as_deref(),
            Some("cafe au lait")
        );
    }
}
