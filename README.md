# BatchDiff · ONES

Native macOS multi-repo Git worktree diff reviewer built with **Rust + GPUI**.

Designed for inspecting unstaged changes across a batch of worktrees belonging to the same iteration (e.g. `~/.t3/worktrees/<repo>/p5056`) in one unified window, with **Side-by-Side** diff by default and zero Git-write clutter.

## Highlights

- **Auto Worktree Batching**: Scans `~/.t3/worktrees/<repo>/<worktree>` concurrently and groups all repositories by iteration name (e.g. `p5056`), displaying real repository names instead of duplicate branch tabs.
- **Side-by-Side & Unified Diff**: Virtualized 120fps scrolling (`uniform_list`), `syntect` syntax highlighting, word-level diff highlights, interactive context expansion, and a clickable right-edge change minimap.
- **Read-Only Review Flow**: Focuses purely on reviewing before handing off commit/push to AI — includes persistent per-file `Reviewed` progress checkmarks, cross-repo `J`/`K` navigation, and lightweight **AI Review Notes** with one-click Markdown export (`repo/path:line — note`).
- **Live FSEvents Refresh**: Automatically detects file modifications across all worktrees in the active batch (ignoring `.git`, `node_modules`, `target`) and refreshes status & diff seamlessly.

## Usage

```bash
# Launch and auto-load the most active batch from ~/.t3/worktrees
cargo run --release

# Jump straight to a specific iteration batch
cargo run --release -- p5056

# Inspect an explicit list of repository/worktree paths
cargo run --release -- ~/.t3/worktrees/ones-project-api/p5056 ~/.t3/worktrees/ppm/p5056

# Package a standalone macOS .app bundle into dist/BatchDiff · ONES.app
./scripts/bundle.sh
```

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `J` / `K` or `⌘↓` / `⌘↑` | Next / previous changed file (across repositories) |
| `]` / `[` | Next / previous diff hunk |
| `R` | Toggle Reviewed checkmark on current file |
| `S` | Toggle Side-by-Side / Unified view |
| `E` | Expand diff context (`3 → 15 → 60 → full`) |
| `⌘K` / `⌘F` | Focus repo/file filter |
| `⌘B` | Collapse / expand sidebar |
| `⌘R` | Refresh active batch |
| `⌘⇧N` | Toggle AI Review Notes drawer |
| `⌘⇧C` | Copy AI Review Notes as Markdown |
| `⌘O` | Open current file in system editor |
| `⌘+` / `⌘-` / `⌘0` | Adjust diff code font size |
| `Esc` | Close popover / return focus to workspace |
