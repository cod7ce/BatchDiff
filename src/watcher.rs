use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

/// Live macOS FSEvents watcher across all worktrees in the active batch,
/// coalescing noisy filesystem bursts with a 350ms debounce window.
pub struct BatchWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<()>,
}

impl BatchWatcher {
    pub fn watch_paths(paths: &[PathBuf]) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel::<()>();
        let last_signal = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(5)));
        let tx_clone = tx.clone();

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else { return };
            if !is_relevant_event(&event) {
                return;
            }
            if let Ok(mut guard) = last_signal.lock() {
                if guard.elapsed() >= Duration::from_millis(350) {
                    *guard = Instant::now();
                    let _ = tx_clone.send(());
                }
            }
        })?;

        for path in paths {
            if path.is_dir() {
                let _ = watcher.watch(path, RecursiveMode::Recursive);
            }
        }

        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }

    /// Non-blocking drain: returns true if at least one relevant change occurred.
    pub fn poll_changed(&self) -> bool {
        let mut changed = false;
        while self.rx.try_recv().is_ok() {
            changed = true;
        }
        changed
    }
}

fn is_relevant_event(event: &Event) -> bool {
    if event.paths.is_empty() {
        return false;
    }
    event.paths.iter().any(|p| !is_ignored_path(p))
}

fn is_ignored_path(path: &Path) -> bool {
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy();
        if matches!(
            s.as_ref(),
            ".git" | "node_modules" | "target" | ".next" | ".turbo" | ".DS_Store"
        ) {
            return true;
        }
    }
    false
}
