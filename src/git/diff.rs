use std::fs;
use std::path::Path;

use crate::git::run_git;
use crate::model::{ChangedFile, DiffScope, LineKind, RawDiffLine, RawFileDiff, RawHunk};

const MAX_RENDER_LINES: usize = 12_000;
const MAX_UNTRACKED_PREVIEW_BYTES: u64 = 4 * 1024 * 1024;

/// Load the raw diff hunks for a changed file under the selected scope and context lines.
pub fn load_file_diff(
    file: &ChangedFile,
    scope: DiffScope,
    context_lines: usize,
    ignore_whitespace: bool,
) -> RawFileDiff {
    if file.is_untracked {
        return load_untracked_file(&file.repo_path.join(&file.key.rel_path));
    }

    let u_arg = format!("-U{context_lines}");
    let rel = file.key.rel_path.as_str();
    let old_rel = file.old_path.as_deref();

    let output = if let Some(sha) = file.commit_hash.as_deref() {
        let mut args = vec!["show", "--format=", "--patch", "-M", &u_arg, "--no-color", "--no-ext-diff"];
        if ignore_whitespace {
            args.push("-w");
        }
        args.push(sha);
        args.push("--");
        if let Some(old) = old_rel {
            args.push(old);
        }
        args.push(rel);
        run_git(&file.repo_path, &args)
    } else {
        match scope {
            DiffScope::Unstaged => {
                let mut args = vec!["diff"];
                if !file.is_unstaged {
                    args.push("--cached");
                }
                args.extend_from_slice(&[&u_arg, "--no-color", "--no-ext-diff"]);
                if ignore_whitespace {
                    args.push("-w");
                }
                args.extend_from_slice(&["--", rel]);
                run_git(&file.repo_path, &args)
            }
            DiffScope::Staged => {
                let mut args = vec!["diff", "--cached", &u_arg, "--no-color", "--no-ext-diff"];
                if ignore_whitespace {
                    args.push("-w");
                }
                args.extend_from_slice(&["--", rel]);
                run_git(&file.repo_path, &args)
            }
            DiffScope::Committed => {
                let base = file.diff_base.as_deref().unwrap_or("HEAD~1");
                let range = format!("{base}..HEAD");
                let mut args = vec!["diff", "-M", &u_arg, "--no-color", "--no-ext-diff"];
                if ignore_whitespace {
                    args.push("-w");
                }
                args.push(&range);
                args.push("--");
                if let Some(old) = old_rel {
                    args.push(old);
                }
                args.push(rel);
                run_git(&file.repo_path, &args)
            }
            DiffScope::All => {
                let base = file.diff_base.as_deref().unwrap_or("HEAD");
                let mut args = vec!["diff", base, "-M", &u_arg, "--no-color", "--no-ext-diff"];
                if ignore_whitespace {
                    args.push("-w");
                }
                args.push("--");
                if let Some(old) = old_rel {
                    args.push(old);
                }
                args.push(rel);
                run_git(&file.repo_path, &args)
            }
        }
    };

    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.trim().is_empty() && scope == DiffScope::All && !ignore_whitespace {
                // Might be an unborn HEAD (brand-new repo with no commits yet)
                if let Ok(cached) = run_git(
                    &file.repo_path,
                    &[
                        "diff",
                        "--cached",
                        &u_arg,
                        "--no-color",
                        "--no-ext-diff",
                        "--",
                        rel,
                    ],
                ) {
                    return parse_unified_diff(&String::from_utf8_lossy(&cached.stdout));
                }
            }
            let mut parsed = parse_unified_diff(&text);
            if ignore_whitespace
                && parsed.hunks.is_empty()
                && !parsed.is_binary
                && parsed.notice.is_none()
            {
                parsed.notice = Some(
                    crate::locale::t("Only whitespace changes in this file (Ignore Whitespace is enabled).")
                        .to_string(),
                );
            }
            parsed
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            RawFileDiff {
                is_binary: false,
                notice: Some(if err.is_empty() {
                    "Unable to compute git diff".to_string()
                } else {
                    err
                }),
                hunks: Vec::new(),
                additions: 0,
                deletions: 0,
            }
        }
        Err(e) => RawFileDiff {
            is_binary: false,
            notice: Some(format!("Failed to execute git diff: {e}")),
            hunks: Vec::new(),
            additions: 0,
            deletions: 0,
        },
    }
}

fn load_untracked_file(full_path: &Path) -> RawFileDiff {
    let meta = match fs::metadata(full_path) {
        Ok(m) => m,
        Err(e) => {
            return RawFileDiff {
                is_binary: false,
                notice: Some(format!("Cannot read file: {e}")),
                hunks: Vec::new(),
                additions: 0,
                deletions: 0,
            };
        }
    };

    if meta.len() > MAX_UNTRACKED_PREVIEW_BYTES {
        return RawFileDiff {
            is_binary: false,
            notice: Some(format!(
                "Untracked file is {:.1} MB — preview skipped to keep UI responsive.",
                meta.len() as f64 / (1024.0 * 1024.0)
            )),
            hunks: Vec::new(),
            additions: 0,
            deletions: 0,
        };
    }

    let bytes = match fs::read(full_path) {
        Ok(b) => b,
        Err(e) => {
            return RawFileDiff {
                is_binary: false,
                notice: Some(format!("Cannot read file: {e}")),
                hunks: Vec::new(),
                additions: 0,
                deletions: 0,
            };
        }
    };

    let probe_len = bytes.len().min(8192);
    if bytes[..probe_len].contains(&0) {
        return RawFileDiff {
            is_binary: true,
            notice: Some(format!("Binary untracked file ({} bytes)", bytes.len())),
            hunks: Vec::new(),
            additions: 0,
            deletions: 0,
        };
    }

    let text = String::from_utf8_lossy(&bytes);
    let mut lines = Vec::new();
    let mut is_truncated = false;
    let mut total_lines = 0usize;

    for (idx, line) in text.lines().enumerate() {
        total_lines = idx + 1;
        if idx >= MAX_RENDER_LINES {
            is_truncated = true;
            break;
        }
        lines.push(RawDiffLine {
            kind: LineKind::Added,
            old_line: None,
            new_line: Some(idx + 1),
            content: line.trim_end_matches('\r').to_string(),
            no_newline: false,
        });
    }

    let shown = lines.len();
    let header = format!("@@ -0,0 +1,{shown} @@ new file (untracked)");
    let notice = if is_truncated {
        Some(format!(
            "Showing first {MAX_RENDER_LINES} lines (file exceeds preview limit)."
        ))
    } else if shown == 0 {
        Some("Empty untracked file (0 bytes).".to_string())
    } else {
        None
    };

    let hunks = if lines.is_empty() {
        Vec::new()
    } else {
        vec![RawHunk {
            header,
            old_start: 0,
            old_count: 0,
            new_start: 1,
            lines,
        }]
    };

    RawFileDiff {
        is_binary: false,
        notice,
        hunks,
        additions: total_lines.min(MAX_RENDER_LINES),
        deletions: 0,
    }
}

/// Parse standard unified diff output into structured hunks and lines.
pub fn parse_unified_diff(text: &str) -> RawFileDiff {
    let mut hunks: Vec<RawHunk> = Vec::new();
    let mut current_hunk: Option<RawHunk> = None;
    let mut old_ln = 0usize;
    let mut new_ln = 0usize;
    let mut additions = 0usize;
    let mut deletions = 0usize;
    let mut total_emitted = 0usize;
    let mut is_binary = false;
    let mut is_truncated = false;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');

        if current_hunk.is_none()
            && (line.starts_with("Binary files ") || line.starts_with("GIT binary patch"))
        {
            is_binary = true;
            break;
        }

        if line.starts_with("@@ ") {
            if let Some(h) = current_hunk.take() {
                hunks.push(h);
            }
            if let Some((os, oc, ns, _nc)) = parse_hunk_header(line) {
                old_ln = os;
                new_ln = ns;
                current_hunk = Some(RawHunk {
                    header: line.to_string(),
                    old_start: os,
                    old_count: oc,
                    new_start: ns,
                    lines: Vec::new(),
                });
            }
            continue;
        }

        let Some(hunk) = current_hunk.as_mut() else {
            continue;
        };

        if total_emitted >= MAX_RENDER_LINES {
            is_truncated = true;
            break;
        }

        if let Some(content) = line.strip_prefix('+') {
            hunk.lines.push(RawDiffLine {
                kind: LineKind::Added,
                old_line: None,
                new_line: Some(new_ln),
                content: content.to_string(),
                no_newline: false,
            });
            new_ln += 1;
            additions += 1;
            total_emitted += 1;
        } else if let Some(content) = line.strip_prefix('-') {
            hunk.lines.push(RawDiffLine {
                kind: LineKind::Deleted,
                old_line: Some(old_ln),
                new_line: None,
                content: content.to_string(),
                no_newline: false,
            });
            old_ln += 1;
            deletions += 1;
            total_emitted += 1;
        } else if let Some(content) = line.strip_prefix(' ') {
            hunk.lines.push(RawDiffLine {
                kind: LineKind::Context,
                old_line: Some(old_ln),
                new_line: Some(new_ln),
                content: content.to_string(),
                no_newline: false,
            });
            old_ln += 1;
            new_ln += 1;
            total_emitted += 1;
        } else if line.starts_with('\\') {
            if let Some(last) = hunk.lines.last_mut() {
                last.no_newline = true;
            }
        } else if line.starts_with("diff --git ") {
            break;
        }
    }

    if let Some(h) = current_hunk.take() {
        hunks.push(h);
    }

    let notice = if is_binary {
        Some("Binary file changed — text diff unavailable.".to_string())
    } else if is_truncated {
        Some(format!(
            "Diff truncated at {MAX_RENDER_LINES} lines for smooth rendering."
        ))
    } else if hunks.is_empty() {
        Some("No textual diff in current scope (mode/whitespace or empty change).".to_string())
    } else {
        None
    };

    RawFileDiff {
        is_binary,
        notice,
        hunks,
        additions,
        deletions,
    }
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    // Example: @@ -38,15 +38,20 @@ func RenderName(ctx, raw)
    let rest = line.strip_prefix("@@ ")?;
    let end = rest.find(" @@")?;
    let range_part = &rest[..end];
    let mut parts = range_part.split_whitespace();
    let old_part = parts.next()?.strip_prefix('-')?;
    let new_part = parts.next()?.strip_prefix('+')?;

    let (os, oc) = parse_range(old_part)?;
    let (ns, nc) = parse_range(new_part)?;
    Some((os, oc, ns, nc))
}

fn parse_range(s: &str) -> Option<(usize, usize)> {
    match s.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((s.parse().ok()?, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_unified_diff() {
        let diff = "\
diff --git a/foo.go b/foo.go
index 111..222 100644
--- a/foo.go
+++ b/foo.go
@@ -10,4 +10,5 @@ func hello()
 line1
-oldLine
+newLine
+addedLine
 line3
";
        let parsed = parse_unified_diff(diff);
        assert!(!parsed.is_binary);
        assert_eq!(parsed.hunks.len(), 1);
        assert_eq!(parsed.additions, 2);
        assert_eq!(parsed.deletions, 1);
        let lines = &parsed.hunks[0].lines;
        assert_eq!(lines[0].old_line, Some(10));
        assert_eq!(lines[1].kind, LineKind::Deleted);
        assert_eq!(lines[2].kind, LineKind::Added);
        assert_eq!(lines[3].new_line, Some(12));
    }
}
