use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use gpui::{App, PromptLevel};

use crate::locale::{Language, current_language};

fn install_symlink(launcher: &Path, bin_dir: &Path) -> io::Result<()> {
    let metadata = fs::metadata(launcher)?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(io::Error::other("CLI launcher is not executable"));
    }
    fs::create_dir_all(bin_dir)?;
    let destination = bin_dir.join("batchdiff");

    match symlink(launcher, &destination) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let previous = fs::read_link(&destination).map_err(|_| error)?;
            let is_known_target = previous == launcher
                || previous.ends_with("BatchDiff · ONES.app/Contents/Resources/batchdiff")
                || previous.ends_with("scripts/batchdiff");
            if !is_known_target {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "{} already exists and points to {}",
                        destination.display(),
                        previous.display()
                    ),
                ));
            }
            let replacement = bin_dir.join(format!(".batchdiff-install-{}", std::process::id()));
            symlink(launcher, &replacement)?;
            let result = fs::rename(&replacement, &destination);
            if result.is_err() {
                let _ = fs::remove_file(replacement);
            }
            result
        }
        result => result,
    }
}

pub fn from_menu(cx: &mut App) {
    let language = current_language();
    let result = (|| -> io::Result<()> {
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| io::Error::other("Home directory unavailable"))?;
        let bin = home.join(".local/bin");
        let executable = std::env::current_exe()?;
        let contents = executable
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("App bundle unavailable"))?;
        let bundled = contents.join("Resources/batchdiff");
        if !bundled.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                match language {
                    Language::Chinese => {
                        "仅支持从已打包的 BatchDiff · ONES.app 中安装命令行工具（未找到 Contents/Resources/batchdiff）。"
                    }
                    Language::English => {
                        "CLI installation requires running from the packaged BatchDiff · ONES.app bundle (Contents/Resources/batchdiff not found)."
                    }
                },
            ));
        }
        install_symlink(&bundled, &bin)
    })();

    let (level, title, detail) = match result {
        Ok(()) => (
            PromptLevel::Info,
            language.text("batchdiff CLI installed"),
            match language {
                Language::Chinese => {
                    "已安装到 ~/.local/bin/batchdiff。\n运行 batchdiff --help 查看所有管理命令；如果 shell 找不到命令，请将 ~/.local/bin 加入 PATH。"
                }
                Language::English => {
                    "Installed to ~/.local/bin/batchdiff.\nRun `batchdiff --help` to see available commands. Add ~/.local/bin to PATH if your shell cannot find it."
                }
            }
            .to_string(),
        ),
        Err(error) => (
            PromptLevel::Warning,
            language.text("Could not install batchdiff CLI"),
            error.to_string(),
        ),
    };

    if let Some(handle) = cx
        .active_window()
        .or_else(|| cx.windows().into_iter().next())
    {
        let _ = handle.update(cx, |_, window, cx| {
            drop(window.prompt(level, title, Some(&detail), &["OK"], cx));
        });
    } else {
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display dialog (item 2 of argv) with title (item 1 of argv) buttons {\"OK\"} default button 1",
                "-e",
                "end run",
                "--",
                title,
                &detail,
            ])
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_known_symlink_and_refuses_unrelated_file() {
        let root = std::env::temp_dir().join(format!(
            "batchdiff-cli-install-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let bin = root.join("bin");
        let app1 = root.join("v1/BatchDiff · ONES.app/Contents/Resources");
        let app2 = root.join("v2/BatchDiff · ONES.app/Contents/Resources");
        fs::create_dir_all(&app1).unwrap();
        fs::create_dir_all(&app2).unwrap();

        let launcher1 = app1.join("batchdiff");
        let launcher2 = app2.join("batchdiff");
        fs::write(&launcher1, "#!/bin/zsh\n").unwrap();
        fs::write(&launcher2, "#!/bin/zsh\n").unwrap();
        fs::set_permissions(&launcher1, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&launcher2, fs::Permissions::from_mode(0o755)).unwrap();

        // First install
        install_symlink(&launcher1, &bin).unwrap();
        assert_eq!(fs::read_link(bin.join("batchdiff")).unwrap(), launcher1);

        // Moving/upgrading app updates symlink atomically
        install_symlink(&launcher2, &bin).unwrap();
        assert_eq!(fs::read_link(bin.join("batchdiff")).unwrap(), launcher2);

        // Unrelated regular file is never clobbered
        fs::remove_file(bin.join("batchdiff")).unwrap();
        fs::write(bin.join("batchdiff"), "unrelated").unwrap();
        assert!(install_symlink(&launcher2, &bin).is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
