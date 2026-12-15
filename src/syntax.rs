use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

use gpui::{HighlightStyle, Hsla, rgba};
use similar::{ChangeTag, TextDiff};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style as SyntectStyle, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::model::{
    DiffScope, FileKey, HighlightedLine, LineKind, MinimapMark, RawDiffLine, RawFileDiff,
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

                let left_line = HighlightedLine {
                    text: text.clone(),
                    highlights: old_spans,
                };
                let right_line = HighlightedLine {
                    text: text.clone(),
                    highlights: new_spans.clone(),
                };

                split_rows.push(SplitRow::Pair {
                    left: Some(SplitCell {
                        line_no: lines[i].old_line.unwrap_or(0),
                        kind: LineKind::Context,
                        line: left_line,
                    }),
                    right: Some(SplitCell {
                        line_no: lines[i].new_line.unwrap_or(0),
                        kind: LineKind::Context,
                        line: right_line,
                    }),
                });

                unified_rows.push(UnifiedRow::Line {
                    kind: LineKind::Context,
                    old_line: lines[i].old_line,
                    new_line: lines[i].new_line,
                    line: HighlightedLine {
                        text,
                        highlights: new_spans,
                    },
                });
                i += 1;
                continue;
            }

            // Collect contiguous non-context lines (deletes followed by adds)
            let mut dels: Vec<&RawDiffLine> = Vec::new();
            let mut adds: Vec<&RawDiffLine> = Vec::new();
            while i < lines.len() && lines[i].kind != LineKind::Context {
                match lines[i].kind {
                    LineKind::Deleted => dels.push(&lines[i]),
                    LineKind::Added => adds.push(&lines[i]),
                    LineKind::Context => unreachable!(),
                }
                i += 1;
            }

            let pair_count = dels.len().max(adds.len());
            let mut rendered_dels: Vec<(usize, HighlightedLine)> = Vec::with_capacity(dels.len());
            let mut rendered_adds: Vec<(usize, HighlightedLine)> = Vec::with_capacity(adds.len());

            for p in 0..pair_count {
                match (dels.get(p), adds.get(p)) {
                    (Some(d), Some(a)) => {
                        let old_text = expand_tabs(&d.content);
                        let new_text = expand_tabs(&a.content);
                        let old_syn = highlight_syntax(&mut old_hl, &old_text, &b.syntax_set);
                        let new_syn = highlight_syntax(&mut new_hl, &new_text, &b.syntax_set);

                        let (del_word_ranges, add_word_ranges) =
                            compute_word_diff_ranges(&old_text, &new_text);

                        let left_hl = HighlightedLine {
                            highlights: merge_highlights(
                                &old_syn,
                                &del_word_ranges,
                                del_word_bg,
                                old_text.len(),
                            ),
                            text: old_text,
                        };
                        let right_hl = HighlightedLine {
                            highlights: merge_highlights(
                                &new_syn,
                                &add_word_ranges,
                                add_word_bg,
                                new_text.len(),
                            ),
                            text: new_text,
                        };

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
                            }),
                            right: Some(SplitCell {
                                line_no: a.new_line.unwrap_or(0),
                                kind: LineKind::Added,
                                line: right_hl.clone(),
                            }),
                        });

                        rendered_dels.push((d.old_line.unwrap_or(0), left_hl));
                        rendered_adds.push((a.new_line.unwrap_or(0), right_hl));
                    }
                    (Some(d), None) => {
                        let old_text = expand_tabs(&d.content);
                        let old_syn = highlight_syntax(&mut old_hl, &old_text, &b.syntax_set);
                        let left_hl = HighlightedLine {
                            text: old_text,
                            highlights: old_syn,
                        };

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
                            }),
                            right: None,
                        });
                        rendered_dels.push((d.old_line.unwrap_or(0), left_hl));
                    }
                    (None, Some(a)) => {
                        let new_text = expand_tabs(&a.content);
                        let new_syn = highlight_syntax(&mut new_hl, &new_text, &b.syntax_set);
                        let right_hl = HighlightedLine {
                            text: new_text,
                            highlights: new_syn,
                        };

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
                            }),
                        });
                        rendered_adds.push((a.new_line.unwrap_or(0), right_hl));
                    }
                    (None, None) => {}
                }
            }

            // Emit unified rows in canonical order: all deletes in block, then all adds.
            for (ol, line) in rendered_dels {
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
                });
            }
            for (nl, line) in rendered_adds {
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

fn display_cols(s: &str) -> usize {
    s.chars()
        .map(|c| {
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
        })
        .sum()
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
}
