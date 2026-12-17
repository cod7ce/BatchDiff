use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

use gpui::{HighlightStyle, Hsla, rgba};
use similar::{ChangeTag, TextDiff};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style as SyntectStyle, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::model::{
    DiffMode, DiffScope, FileKey, HighlightedLine, LineKind, MinimapMark, RawDiffLine, RawFileDiff,
    RenderedFileDiff, SplitCell, SplitRow, UnifiedRow,
};

struct HighlighterBundle {
    syntax_set: SyntaxSet,
    dark_theme: Theme,
    light_theme: Theme,
}

fn bundle() -> &'static HighlighterBundle {
    static BUNDLE: OnceLock<HighlighterBundle> = OnceLock::new();
    BUNDLE.get_or_init(|| {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let dark_theme = theme_set
            .themes
            .get("base16-ocean.dark")
            .or_else(|| theme_set.themes.get("base16-eighties.dark"))
            .or_else(|| theme_set.themes.values().next())
            .cloned()
            .unwrap_or_default();
        let light_theme = theme_set
            .themes
            .get("InspiredGitHub")
            .or_else(|| theme_set.themes.get("base16-ocean.light"))
            .or_else(|| theme_set.themes.values().next())
            .cloned()
            .unwrap_or_default();
        HighlighterBundle {
            syntax_set,
            dark_theme,
            light_theme,
        }
    })
}

fn syntax_for_path<'a>(ss: &'a SyntaxSet, rel_path: &str) -> &'a SyntaxReference {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    if let Some(ext_str) = ext.as_deref() {
        if let Some(syn) = ss.find_syntax_by_extension(ext_str) {
            return syn;
        }
        // Friendly fallbacks for extensions missing from syntect's default set
        let mapped = match ext_str {
            "ts" | "tsx" | "jsx" | "mjs" | "cjs" => Some("js"),
            "yml" => Some("yaml"),
            "toml" | "conf" | "ini" => Some("ini"),
            "proto" => Some("c"),
            "dockerfile" => Some("sh"),
            "mod" | "sum" => Some("go"),
            _ => None,
        };
        if let Some(m) = mapped
            && let Some(syn) = ss.find_syntax_by_extension(m)
        {
            return syn;
        }
    }

    if let Some(name) = Path::new(rel_path).file_name().and_then(|s| s.to_str())
        && let Some(syn) = ss.find_syntax_by_extension(name)
    {
        return syn;
    }

    ss.find_syntax_plain_text()
}

/// Convert a `RawFileDiff` into a syntax-highlighted, word-diffed `RenderedFileDiff`
/// for both Side-by-Side (Split) and Unified views.
pub fn build_rendered_diff(
    key: FileKey,
    scope: DiffScope,
    context_lines: usize,
    raw: RawFileDiff,
    is_dark: bool,
    show_whitespace: bool,
) -> RenderedFileDiff {
    let b = bundle();
    let syntax = syntax_for_path(&b.syntax_set, &key.rel_path);
    let syn_theme = if is_dark {
        &b.dark_theme
    } else {
        &b.light_theme
    };
    let del_word_bg: Hsla = if is_dark {
        rgba(0xf8514957).into()
    } else {
        rgba(0xcf222e42).into()
    };
    let add_word_bg: Hsla = if is_dark {
        rgba(0x3fb95057).into()
    } else {
        rgba(0x2da44e4a).into()
    };

    let mut split_rows = Vec::new();
    let mut unified_rows = Vec::new();
    let mut split_hunk_indices = Vec::new();
    let mut unified_hunk_indices = Vec::new();
    let mut split_marks = Vec::new();
    let mut unified_marks = Vec::new();

    if let Some(notice) = raw.notice {
        if raw.hunks.is_empty() {
            split_rows.push(SplitRow::Notice(notice.clone()));
            unified_rows.push(UnifiedRow::Notice(notice));
            return RenderedFileDiff {
                key,
                scope,
                context_lines,
                raw_hunks: Vec::new(),
                split_rows,
                unified_rows,
                split_hunk_indices,
                unified_hunk_indices,
                split_marks,
                unified_marks,
                max_split_cols: 0,
                max_unified_cols: 0,
            };
        } else {
            split_rows.push(SplitRow::Notice(notice.clone()));
            unified_rows.push(UnifiedRow::Notice(notice));
        }
    }

    let mut prev_old_end = 1usize;

    for (hunk_index, hunk) in raw.hunks.iter().enumerate() {
        let gap = if hunk_index == 0 {
            hunk.old_start.saturating_sub(1)
        } else {
            hunk.old_start.saturating_sub(prev_old_end)
        };
        let expandable = if gap > 0 { Some(gap) } else { None };
        prev_old_end = hunk.old_start + hunk.old_count;

        split_hunk_indices.push(split_rows.len());
        split_rows.push(SplitRow::HunkHeader {
            header: hunk.header.clone(),
            expandable_lines: expandable,
        });

        unified_hunk_indices.push(unified_rows.len());
        unified_rows.push(UnifiedRow::HunkHeader {
            header: hunk.header.clone(),
            expandable_lines: expandable,
        });

        // Use independent highlighters for old & new sides so multiline comments/strings stay accurate.
        let mut old_hl = HighlightLines::new(syntax, syn_theme);
        let mut new_hl = HighlightLines::new(syntax, syn_theme);

        // Process lines in blocks: context runs vs contiguous delete/add runs.
        let lines = &hunk.lines;
        let mut i = 0;
        while i < lines.len() {
            if lines[i].kind == LineKind::Context {
                let text = expand_tabs(&lines[i].content);
                let old_spans = highlight_syntax(&mut old_hl, &text, &b.syntax_set);
                let new_spans = highlight_syntax(&mut new_hl, &text, &b.syntax_set);

                let left_line = finalize_line(
                    &lines[i].content,
                    HighlightedLine {
                        text: text.clone(),
                        highlights: old_spans,
                    },
                    is_dark,
                    show_whitespace,
                );
                let right_line = finalize_line(
                    &lines[i].content,
                    HighlightedLine {
                        text,
                        highlights: new_spans,
                    },
                    is_dark,
                    show_whitespace,
                );

                split_rows.push(SplitRow::Pair {
                    left: Some(SplitCell {
                        line_no: lines[i].old_line.unwrap_or(0),
                        kind: LineKind::Context,
                        line: left_line,
                        is_continuation: false,
                        hunk_idx: hunk_index,
                        raw_line_idx: i,
                    }),
                    right: Some(SplitCell {
                        line_no: lines[i].new_line.unwrap_or(0),
                        kind: LineKind::Context,
                        line: right_line.clone(),
                        is_continuation: false,
                        hunk_idx: hunk_index,
                        raw_line_idx: i,
                    }),
                });

                unified_rows.push(UnifiedRow::Line {
                    kind: LineKind::Context,
                    old_line: lines[i].old_line,
                    new_line: lines[i].new_line,
                    line: right_line,
                    is_continuation: false,
                    hunk_idx: hunk_index,
                    raw_line_idx: i,
                });
                i += 1;
                continue;
            }

            // Collect contiguous non-context lines (deletes followed by adds), keeping raw index
            let mut dels: Vec<(usize, &RawDiffLine)> = Vec::new();
            let mut adds: Vec<(usize, &RawDiffLine)> = Vec::new();
            while i < lines.len() && lines[i].kind != LineKind::Context {
                match lines[i].kind {
                    LineKind::Deleted => dels.push((i, &lines[i])),
                    LineKind::Added => adds.push((i, &lines[i])),
                    LineKind::Context => unreachable!(),
                }
                i += 1;
            }

            let pair_count = dels.len().max(adds.len());
            let mut rendered_dels: Vec<(usize, usize, HighlightedLine)> =
                Vec::with_capacity(dels.len());
            let mut rendered_adds: Vec<(usize, usize, HighlightedLine)> =
                Vec::with_capacity(adds.len());

            for p in 0..pair_count {
                match (dels.get(p), adds.get(p)) {
                    (Some(&(d_raw_idx, d)), Some(&(a_raw_idx, a))) => {
                        let old_text = expand_tabs(&d.content);
                        let new_text = expand_tabs(&a.content);
                        let old_syn = highlight_syntax(&mut old_hl, &old_text, &b.syntax_set);
                        let new_syn = highlight_syntax(&mut new_hl, &new_text, &b.syntax_set);

                        let (del_word_ranges, add_word_ranges) =
                            compute_word_diff_ranges(&old_text, &new_text);

                        let left_hl = finalize_line(
                            &d.content,
                            HighlightedLine {
                                highlights: merge_highlights(
                                    &old_syn,
                                    &del_word_ranges,
                                    del_word_bg,
                                    old_text.len(),
                                ),
                                text: old_text,
                            },
                            is_dark,
                            show_whitespace,
                        );
                        let right_hl = finalize_line(
                            &a.content,
                            HighlightedLine {
                                highlights: merge_highlights(
                                    &new_syn,
                                    &add_word_ranges,
                                    add_word_bg,
                                    new_text.len(),
                                ),
                                text: new_text,
                            },
                            is_dark,
                            show_whitespace,
                        );

                        let row_idx = split_rows.len();
                        split_marks.push(MinimapMark {
                            row_index: row_idx,
                            kind: LineKind::Added,
                        });
                        split_rows.push(SplitRow::Pair {
                            left: Some(SplitCell {
                                line_no: d.old_line.unwrap_or(0),
                                kind: LineKind::Deleted,
                                line: left_hl.clone(),
                                is_continuation: false,
                                hunk_idx: hunk_index,
                                raw_line_idx: d_raw_idx,
                            }),
                            right: Some(SplitCell {
                                line_no: a.new_line.unwrap_or(0),
                                kind: LineKind::Added,
                                line: right_hl.clone(),
                                is_continuation: false,
                                hunk_idx: hunk_index,
                                raw_line_idx: a_raw_idx,
                            }),
                        });

                        rendered_dels.push((d_raw_idx, d.old_line.unwrap_or(0), left_hl));
                        rendered_adds.push((a_raw_idx, a.new_line.unwrap_or(0), right_hl));
                    }
                    (Some(&(d_raw_idx, d)), None) => {
                        let old_text = expand_tabs(&d.content);
                        let old_syn = highlight_syntax(&mut old_hl, &old_text, &b.syntax_set);
                        let left_hl = finalize_line(
                            &d.content,
                            HighlightedLine {
                                text: old_text,
                                highlights: old_syn,
                            },
                            is_dark,
                            show_whitespace,
                        );

                        let row_idx = split_rows.len();
                        split_marks.push(MinimapMark {
                            row_index: row_idx,
                            kind: LineKind::Deleted,
                        });
                        split_rows.push(SplitRow::Pair {
                            left: Some(SplitCell {
                                line_no: d.old_line.unwrap_or(0),
                                kind: LineKind::Deleted,
                                line: left_hl.clone(),
                                is_continuation: false,
                                hunk_idx: hunk_index,
                                raw_line_idx: d_raw_idx,
                            }),
                            right: None,
                        });
                        rendered_dels.push((d_raw_idx, d.old_line.unwrap_or(0), left_hl));
                    }
                    (None, Some(&(a_raw_idx, a))) => {
                        let new_text = expand_tabs(&a.content);
                        let new_syn = highlight_syntax(&mut new_hl, &new_text, &b.syntax_set);
                        let right_hl = finalize_line(
                            &a.content,
                            HighlightedLine {
                                text: new_text,
                                highlights: new_syn,
                            },
                            is_dark,
                            show_whitespace,
                        );

                        let row_idx = split_rows.len();
                        split_marks.push(MinimapMark {
                            row_index: row_idx,
                            kind: LineKind::Added,
                        });
                        split_rows.push(SplitRow::Pair {
                            left: None,
                            right: Some(SplitCell {
                                line_no: a.new_line.unwrap_or(0),
                                kind: LineKind::Added,
                                line: right_hl.clone(),
                                is_continuation: false,
                                hunk_idx: hunk_index,
                                raw_line_idx: a_raw_idx,
                            }),
                        });
                        rendered_adds.push((a_raw_idx, a.new_line.unwrap_or(0), right_hl));
                    }
                    (None, None) => {}
                }
            }

            // Emit unified rows in canonical order: all deletes in block, then all adds.
            for (raw_idx, ol, line) in rendered_dels {
                let idx = unified_rows.len();
                unified_marks.push(MinimapMark {
                    row_index: idx,
                    kind: LineKind::Deleted,
                });
                unified_rows.push(UnifiedRow::Line {
                    kind: LineKind::Deleted,
                    old_line: Some(ol),
                    new_line: None,
                    line,
                    is_continuation: false,
                    hunk_idx: hunk_index,
                    raw_line_idx: raw_idx,
                });
            }
            for (raw_idx, nl, line) in rendered_adds {
                let idx = unified_rows.len();
                unified_marks.push(MinimapMark {
                    row_index: idx,
                    kind: LineKind::Added,
                });
                unified_rows.push(UnifiedRow::Line {
                    kind: LineKind::Added,
                    old_line: None,
                    new_line: Some(nl),
                    line,
                    is_continuation: false,
                    hunk_idx: hunk_index,
                    raw_line_idx: raw_idx,
                });
            }
        }
    }

    let max_split_cols = split_rows
        .iter()
        .filter_map(|row| match row {
            SplitRow::Pair { left, right } => {
                let l = left.as_ref().map(|c| display_cols(&c.line.text)).unwrap_or(0);
                let r = right.as_ref().map(|c| display_cols(&c.line.text)).unwrap_or(0);
                Some(l.max(r))
            }
            _ => None,
        })
        .max()
        .unwrap_or(0);

    let max_unified_cols = unified_rows
        .iter()
        .filter_map(|row| match row {
            UnifiedRow::Line { line, .. } => Some(display_cols(&line.text)),
            _ => None,
        })
        .max()
        .unwrap_or(0);

    RenderedFileDiff {
        key,
        scope,
        context_lines,
        raw_hunks: raw.hunks,
        split_rows,
        unified_rows,
        split_hunk_indices,
        unified_hunk_indices,
        split_marks,
        unified_marks,
        max_split_cols,
        max_unified_cols,
    }
}

fn char_display_width(c: char) -> usize {
    let cp = c as u32;
    if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x20000..=0x3FFFD).contains(&cp)
    {
        2
    } else {
        1
    }
}

fn display_cols(s: &str) -> usize {
    s.chars().map(char_display_width).sum()
}

fn finalize_line(
    raw_content: &str,
    hl: HighlightedLine,
    is_dark: bool,
    show_whitespace: bool,
) -> HighlightedLine {
    if !show_whitespace {
        return hl;
    }
    apply_whitespace_markers(raw_content, hl, is_dark)
}

/// Replace spaces with `·` and tabs with `→   `, highlighting invisible characters subtly
/// and emphasizing trailing whitespace in rose while preserving syntax + word-diff highlights.
fn apply_whitespace_markers(
    raw_content: &str,
    hl: HighlightedLine,
    is_dark: bool,
) -> HighlightedLine {
    if raw_content.is_empty() {
        return hl;
    }

    let trailing_raw_idx = raw_content
        .char_indices()
        .rev()
        .take_while(|&(_, ch)| ch == ' ' || ch == '\t')
        .last()
        .map(|(idx, _)| idx)
        .unwrap_or(raw_content.len());

    let orig_len = hl.text.len();
    let mut orig_to_new = vec![0usize; orig_len + 1];
    let mut new_text = String::with_capacity(orig_len + 16);
    // (byte_range_in_new_text, is_tab_glyph, is_trailing)
    let mut ws_spans: Vec<(Range<usize>, bool, bool)> = Vec::new();
    let mut trailing_bg_spans: Vec<Range<usize>> = Vec::new();

    let mut orig_pos = 0usize;
    for (raw_idx, ch) in raw_content.char_indices() {
        let is_trailing = raw_idx >= trailing_raw_idx;
        let new_start = new_text.len();
        if ch == '\t' {
            new_text.push('→');
            let arrow_end = new_text.len();
            new_text.push_str("   ");
            let new_end = new_text.len();
            if orig_pos <= orig_len {
                orig_to_new[orig_pos] = new_start;
            }
            if orig_pos + 1 <= orig_len {
                orig_to_new[orig_pos + 1] = arrow_end;
            }
            if orig_pos + 2 <= orig_len {
                orig_to_new[orig_pos + 2] = arrow_end + 1;
            }
            if orig_pos + 3 <= orig_len {
                orig_to_new[orig_pos + 3] = arrow_end + 2;
            }
            if orig_pos + 4 <= orig_len {
                orig_to_new[orig_pos + 4] = new_end;
            }
            ws_spans.push((new_start..arrow_end, true, is_trailing));
            if is_trailing {
                trailing_bg_spans.push(new_start..new_end);
            }
            orig_pos += 4;
        } else if ch == ' ' {
            new_text.push('·');
            let new_end = new_text.len();
            if orig_pos <= orig_len {
                orig_to_new[orig_pos] = new_start;
            }
            if orig_pos + 1 <= orig_len {
                orig_to_new[orig_pos + 1] = new_end;
            }
            ws_spans.push((new_start..new_end, false, is_trailing));
            if is_trailing {
                trailing_bg_spans.push(new_start..new_end);
            }
            orig_pos += 1;
        } else {
            let clen = ch.len_utf8();
            new_text.push(ch);
            for k in 0..=clen {
                if orig_pos + k <= orig_len {
                    orig_to_new[orig_pos + k] = new_start + k;
                }
            }
            orig_pos += clen;
        }
    }
    if orig_pos <= orig_len {
        orig_to_new[orig_len] = new_text.len();
    }

    if ws_spans.is_empty() {
        return hl;
    }

    let new_len = new_text.len();
    let mut remapped: Vec<(Range<usize>, HighlightStyle)> = Vec::with_capacity(hl.highlights.len());
    for (r, style) in hl.highlights {
        let s = orig_to_new[r.start.min(orig_len)];
        let e = orig_to_new[r.end.min(orig_len)];
        if e > s && e <= new_len {
            remapped.push((s..e, style));
        }
    }

    let space_fg: Hsla = if is_dark {
        rgba(0x6e7b9495).into()
    } else {
        rgba(0x7d8590a0).into()
    };
    let tab_fg: Hsla = if is_dark {
        rgba(0x60a5fab0).into()
    } else {
        rgba(0x0969dab0).into()
    };
    let trail_fg: Hsla = if is_dark {
        rgba(0xff7b72d8).into()
    } else {
        rgba(0xcf222ed8).into()
    };
    let trail_bg: Hsla = if is_dark {
        rgba(0xf8514948).into()
    } else {
        rgba(0xcf222e36).into()
    };

    let mut points: Vec<usize> =
        Vec::with_capacity(remapped.len() * 2 + ws_spans.len() * 2 + trailing_bg_spans.len() * 2 + 2);
    points.push(0);
    points.push(new_len);
    for (r, _) in &remapped {
        points.push(r.start);
        points.push(r.end);
    }
    for (r, _, _) in &ws_spans {
        points.push(r.start);
        points.push(r.end);
    }
    for r in &trailing_bg_spans {
        points.push(r.start);
        points.push(r.end);
    }
    points.sort_unstable();
    points.dedup();

    let mut merged = Vec::with_capacity(points.len());
    for win in points.windows(2) {
        let start = win[0];
        let end = win[1];
        if start >= end {
            continue;
        }
        let mut style = HighlightStyle::default();
        let mut has_any = false;

        if let Some((_, base)) = remapped.iter().find(|(r, _)| r.start <= start && r.end >= end) {
            style = *base;
            has_any = true;
        }
        if let Some(&(_, is_tab, is_trail)) =
            ws_spans.iter().find(|(r, _, _)| r.start <= start && r.end >= end)
        {
            style.color = Some(if is_trail {
                trail_fg
            } else if is_tab {
                tab_fg
            } else {
                space_fg
            });
            has_any = true;
        }
        if trailing_bg_spans
            .iter()
            .any(|r| r.start <= start && r.end >= end)
        {
            style.background_color = Some(trail_bg);
            has_any = true;
        }
        if has_any {
            merged.push((start..end, style));
        }
    }

    HighlightedLine {
        text: new_text,
        highlights: merged,
    }
}

/// Visual-line-wrapped diff representation for `uniform_list` soft wrap rendering.
#[derive(Debug, Clone)]
pub struct WrappedDiffView {
    pub split_rows: Vec<SplitRow>,
    pub unified_rows: Vec<UnifiedRow>,
    pub hunk_indices: Vec<usize>,
    pub marks: Vec<MinimapMark>,
}

impl WrappedDiffView {
    pub fn build(diff: &RenderedFileDiff, mode: DiffMode, wrap_cols: usize) -> Self {
        let max_cols = wrap_cols.max(12);
        match mode {
            DiffMode::Split => {
                let mut split_rows = Vec::with_capacity(diff.split_rows.len());
                let mut hunk_indices = Vec::with_capacity(diff.split_hunk_indices.len());
                let mut marks = Vec::with_capacity(diff.split_marks.len());

                for row in &diff.split_rows {
                    match row {
                        SplitRow::HunkHeader {
                            header,
                            expandable_lines,
                        } => {
                            hunk_indices.push(split_rows.len());
                            split_rows.push(SplitRow::HunkHeader {
                                header: header.clone(),
                                expandable_lines: *expandable_lines,
                            });
                        }
                        SplitRow::Notice(msg) => {
                            split_rows.push(SplitRow::Notice(msg.clone()));
                        }
                        SplitRow::Pair { left, right } => {
                            let l_chunks = left
                                .as_ref()
                                .map(|c| wrap_highlighted_line(&c.line, max_cols));
                            let r_chunks = right
                                .as_ref()
                                .map(|c| wrap_highlighted_line(&c.line, max_cols));
                            let n = l_chunks
                                .as_ref()
                                .map(|v| v.len())
                                .unwrap_or(0)
                                .max(r_chunks.as_ref().map(|v| v.len()).unwrap_or(0))
                                .max(1);
                            let mark_kind = match (
                                left.as_ref().map(|c| c.kind),
                                right.as_ref().map(|c| c.kind),
                            ) {
                                (_, Some(LineKind::Added)) => Some(LineKind::Added),
                                (Some(LineKind::Deleted), _) => Some(LineKind::Deleted),
                                _ => None,
                            };
                            for k in 0..n {
                                let row_ix = split_rows.len();
                                if let Some(kind) = mark_kind {
                                    marks.push(MinimapMark {
                                        row_index: row_ix,
                                        kind,
                                    });
                                }
                                let l_cell = left.as_ref().and_then(|c| {
                                    l_chunks.as_ref().and_then(|v| v.get(k)).map(|hl| SplitCell {
                                        line_no: c.line_no,
                                        kind: c.kind,
                                        line: hl.clone(),
                                        is_continuation: k > 0,
                                        hunk_idx: c.hunk_idx,
                                        raw_line_idx: c.raw_line_idx,
                                    })
                                });
                                let r_cell = right.as_ref().and_then(|c| {
                                    r_chunks.as_ref().and_then(|v| v.get(k)).map(|hl| SplitCell {
                                        line_no: c.line_no,
                                        kind: c.kind,
                                        line: hl.clone(),
                                        is_continuation: k > 0,
                                        hunk_idx: c.hunk_idx,
                                        raw_line_idx: c.raw_line_idx,
                                    })
                                });
                                split_rows.push(SplitRow::Pair {
                                    left: l_cell,
                                    right: r_cell,
                                });
                            }
                        }
                    }
                }

                Self {
                    split_rows,
                    unified_rows: Vec::new(),
                    hunk_indices,
                    marks,
                }
            }
            DiffMode::Unified => {
                let mut unified_rows = Vec::with_capacity(diff.unified_rows.len());
                let mut hunk_indices = Vec::with_capacity(diff.unified_hunk_indices.len());
                let mut marks = Vec::with_capacity(diff.unified_marks.len());

                for row in &diff.unified_rows {
                    match row {
                        UnifiedRow::HunkHeader {
                            header,
                            expandable_lines,
                        } => {
                            hunk_indices.push(unified_rows.len());
                            unified_rows.push(UnifiedRow::HunkHeader {
                                header: header.clone(),
                                expandable_lines: *expandable_lines,
                            });
                        }
                        UnifiedRow::Notice(msg) => {
                            unified_rows.push(UnifiedRow::Notice(msg.clone()));
                        }
                        UnifiedRow::Line {
                            kind,
                            old_line,
                            new_line,
                            line,
                            hunk_idx,
                            raw_line_idx,
                            ..
                        } => {
                            let chunks = wrap_highlighted_line(line, max_cols);
                            for (k, chunk) in chunks.into_iter().enumerate() {
                                let row_ix = unified_rows.len();
                                if *kind != LineKind::Context {
                                    marks.push(MinimapMark {
                                        row_index: row_ix,
                                        kind: *kind,
                                    });
                                }
                                unified_rows.push(UnifiedRow::Line {
                                    kind: *kind,
                                    old_line: *old_line,
                                    new_line: *new_line,
                                    line: chunk,
                                    is_continuation: k > 0,
                                    hunk_idx: *hunk_idx,
                                    raw_line_idx: *raw_line_idx,
                                });
                            }
                        }
                    }
                }

                Self {
                    split_rows: Vec::new(),
                    unified_rows,
                    hunk_indices,
                    marks,
                }
            }
        }
    }
}

/// Split a `HighlightedLine` into visual lines whose display column width is `<= max_cols`,
/// slicing and shifting all syntax/word-diff highlight byte ranges cleanly at char boundaries.
pub fn wrap_highlighted_line(line: &HighlightedLine, max_cols: usize) -> Vec<HighlightedLine> {
    let max_cols = max_cols.max(8);
    if display_cols(&line.text) <= max_cols {
        return vec![line.clone()];
    }

    let mut chunk_ranges: Vec<Range<usize>> = Vec::new();
    let mut cur_start = 0usize;
    let mut cur_cols = 0usize;

    for (idx, ch) in line.text.char_indices() {
        let w = char_display_width(ch);
        if cur_cols + w > max_cols && idx > cur_start {
            chunk_ranges.push(cur_start..idx);
            cur_start = idx;
            cur_cols = w;
        } else {
            cur_cols += w;
        }
    }
    chunk_ranges.push(cur_start..line.text.len());

    chunk_ranges
        .into_iter()
        .map(|chunk| {
            let sub_text = line.text[chunk.clone()].to_string();
            let mut sub_hl = Vec::new();
            for (r, style) in &line.highlights {
                if r.end <= chunk.start || r.start >= chunk.end {
                    continue;
                }
                let s = r.start.max(chunk.start) - chunk.start;
                let e = r.end.min(chunk.end) - chunk.start;
                if e > s {
                    sub_hl.push((s..e, *style));
                }
            }
            HighlightedLine {
                text: sub_text,
                highlights: sub_hl,
            }
        })
        .collect()
}

fn expand_tabs(s: &str) -> String {
    if !s.contains('\t') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch == '\t' {
            out.push_str("    ");
        } else {
            out.push(ch);
        }
    }
    out
}

fn highlight_syntax(
    hl: &mut HighlightLines<'_>,
    line: &str,
    ss: &SyntaxSet,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if line.is_empty() || line.len() > 2000 {
        return Vec::new();
    }
    let mut with_nl = String::with_capacity(line.len() + 1);
    with_nl.push_str(line);
    with_nl.push('\n');

    let Ok(regions) = hl.highlight_line(&with_nl, ss) else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(regions.len());
    let mut offset = 0usize;
    let max_len = line.len();

    for (style, slice) in regions {
        let len = slice.len();
        if offset >= max_len {
            break;
        }
        let end = (offset + len).min(max_len);
        if end > offset {
            out.push((offset..end, syntect_to_gpui(style)));
        }
        offset += len;
    }

    out
}

fn syntect_to_gpui(style: SyntectStyle) -> HighlightStyle {
    let c = style.foreground;
    let hex = ((c.r as u32) << 24) | ((c.g as u32) << 16) | ((c.b as u32) << 8) | 0xff;
    let color: Hsla = rgba(hex).into();
    let mut hs = HighlightStyle {
        color: Some(color),
        ..Default::default()
    };
    if style.font_style.contains(FontStyle::ITALIC) {
        hs.font_style = Some(gpui::FontStyle::Italic);
    }
    if style.font_style.contains(FontStyle::BOLD) {
        hs.font_weight = Some(gpui::FontWeight::SEMIBOLD);
    }
    hs
}

fn compute_word_diff_ranges(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    // Skip word diff on huge single lines to keep rendering instant
    if old.len() > 800 || new.len() > 800 {
        return (Vec::new(), Vec::new());
    }
    let diff = TextDiff::from_words(old, new);
    let mut old_ranges = Vec::new();
    let mut new_ranges = Vec::new();
    let mut old_pos = 0usize;
    let mut new_pos = 0usize;

    for change in diff.iter_all_changes() {
        let len = change.value().len();
        match change.tag() {
            ChangeTag::Equal => {
                old_pos += len;
                new_pos += len;
            }
            ChangeTag::Delete => {
                if len > 0 {
                    old_ranges.push(old_pos..(old_pos + len));
                }
                old_pos += len;
            }
            ChangeTag::Insert => {
                if len > 0 {
                    new_ranges.push(new_pos..(new_pos + len));
                }
                new_pos += len;
            }
        }
    }

    (old_ranges, new_ranges)
}

/// Merge syntax foreground spans with word-diff background ranges into a strictly
/// sorted, non-overlapping highlight list required by GPUI `StyledText`.
fn merge_highlights(
    syntax: &[(Range<usize>, HighlightStyle)],
    word_ranges: &[Range<usize>],
    word_bg: Hsla,
    text_len: usize,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if word_ranges.is_empty() {
        return syntax.to_vec();
    }
    if text_len == 0 {
        return Vec::new();
    }

    let mut points: Vec<usize> = Vec::with_capacity(syntax.len() * 2 + word_ranges.len() * 2 + 2);
    points.push(0);
    points.push(text_len);
    for (r, _) in syntax {
        points.push(r.start.min(text_len));
        points.push(r.end.min(text_len));
    }
    for r in word_ranges {
        points.push(r.start.min(text_len));
        points.push(r.end.min(text_len));
    }
    points.sort_unstable();
    points.dedup();

    let mut out = Vec::with_capacity(points.len());
    for win in points.windows(2) {
        let start = win[0];
        let end = win[1];
        if start >= end {
            continue;
        }
        let mut style = HighlightStyle::default();
        let mut has_any = false;

        if let Some((_, syn_style)) = syntax.iter().find(|(r, _)| r.start <= start && r.end >= end)
        {
            style = *syn_style;
            has_any = true;
        }

        if word_ranges.iter().any(|r| r.start <= start && r.end >= end) {
            style.background_color = Some(word_bg);
            has_any = true;
        }

        if has_any {
            out.push((start..end, style));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_syntax_and_word_highlights_without_overlap() {
        let old = "  return translate(lang, \"任务\")";
        let new = "  return renderTags(tags, \"任务名称\")";
        let (dr, ar) = compute_word_diff_ranges(old, new);
        assert!(!dr.is_empty());
        assert!(!ar.is_empty());

        let syn = vec![
            (2..8, HighlightStyle::default()),
            (9..19, HighlightStyle::default()),
        ];
        let merged = merge_highlights(&syn, &ar, rgba(0x3fb95057).into(), new.len());
        for w in merged.windows(2) {
            assert!(w[0].0.end <= w[1].0.start);
        }
        for (r, _) in &merged {
            assert!(new.is_char_boundary(r.start));
            assert!(new.is_char_boundary(r.end));
        }
    }

    #[test]
    fn whitespace_markers_preserve_char_boundaries_and_flag_trailing() {
        let raw = "\tlet x = \"中文\"  ";
        let expanded = expand_tabs(raw);
        let base = HighlightedLine {
            text: expanded.clone(),
            highlights: vec![(4..7, HighlightStyle::default())],
        };
        let marked = apply_whitespace_markers(raw, base, true);
        assert!(marked.text.starts_with("→   "));
        assert!(marked.text.ends_with("··"));
        for w in marked.highlights.windows(2) {
            assert!(w[0].0.end <= w[1].0.start);
        }
        for (r, _) in &marked.highlights {
            assert!(marked.text.is_char_boundary(r.start));
            assert!(marked.text.is_char_boundary(r.end));
        }
        // Trailing dots should carry a trailing background highlight
        let last = marked.highlights.last().unwrap();
        assert!(last.1.background_color.is_some());
    }

    #[test]
    fn wrap_highlighted_line_splits_cjk_and_remaps_highlights() {
        let text = "    description = \"强制重建向量索引并覆盖旧分片缓存\"".to_string();
        let hl = HighlightedLine {
            highlights: vec![(4..15, HighlightStyle::default()), (18..text.len(), HighlightStyle::default())],
            text,
        };
        let chunks = wrap_highlighted_line(&hl, 20);
        assert!(chunks.len() >= 3);
        let rejoined: String = chunks.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(rejoined, hl.text);
        for chunk in &chunks {
            assert!(display_cols(&chunk.text) <= 20);
            for (r, _) in &chunk.highlights {
                assert!(chunk.text.is_char_boundary(r.start));
                assert!(chunk.text.is_char_boundary(r.end));
                assert!(r.end <= chunk.text.len());
            }
        }
    }
}
