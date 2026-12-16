use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::git::discovery::expand_tilde;

/// Control-plane commands sent from the `batchdiff` CLI to the running GUI app over Unix socket.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum ControlCommand {
    Ping,
    GroupList,
    GroupCreate {
        name: String,
        #[serde(default)]
        repos: Vec<PathBuf>,
        #[serde(default)]
        scan: Option<PathBuf>,
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        dirty_only: bool,
        #[serde(default)]
        upsert: bool,
        #[serde(default)]
        open: bool,
        #[serde(default)]
        no_focus: bool,
    },
    GroupAdd {
        group: String,
        #[serde(default)]
        repos: Vec<PathBuf>,
        #[serde(default)]
        scan: Option<PathBuf>,
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        dirty_only: bool,
    },
    GroupRemove {
        group: String,
        #[serde(default)]
        repos: Vec<String>,
        #[serde(default)]
        branch: Option<String>,
    },
    GroupRename {
        group: String,
        name: String,
    },
    GroupDelete {
        group: String,
    },
    TabList,
    TabOpen {
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        batch: Option<String>,
        #[serde(default)]
        no_focus: bool,
    },
    TabFocus {
        tab: String,
    },
    TabClose {
        tab: String,
    },
    OpenPath {
        path: PathBuf,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        no_focus: bool,
    },
    Refresh,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Reply {
    pub fn success(result: impl Serialize) -> Self {
        Self {
            ok: true,
            result: serde_json::to_value(result).ok(),
            error: None,
        }
    }

    pub fn failure(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            result: None,
            error: Some(error.into()),
        }
    }
}

pub struct Request {
    pub command: ControlCommand,
    pub reply: SyncSender<Reply>,
}

pub struct Endpoint {
    pub receiver: Receiver<Request>,
    path: PathBuf,
    stop: Sender<()>,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let _ = fs::remove_file(&self.path);
    }
}

pub fn config_directory() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".config").join("batchdiff"))
        .ok_or_else(|| "HOME directory unavailable".to_string())
}

pub fn socket_path() -> Result<PathBuf, String> {
    if let Ok(override_path) = std::env::var("BATCHDIFF_CONTROL_SOCKET") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    Ok(config_directory()?.join("control.sock"))
}

impl Endpoint {
    pub fn start() -> Option<Self> {
        let path = socket_path().ok()?;
        Self::start_at(path)
    }

    pub fn start_at(path: PathBuf) -> Option<Self> {
        let directory = path.parent()?;
        fs::create_dir_all(directory).ok()?;
        let _ = fs::set_permissions(directory, fs::Permissions::from_mode(0o700));

        // If another live BatchDiff instance owns the socket, do not hijack it.
        if UnixStream::connect(&path).is_ok() {
            return None;
        }
        if let Ok(metadata) = fs::symlink_metadata(&path) {
            if !metadata.file_type().is_socket() {
                return None;
            }
            let _ = fs::remove_file(&path);
        }

        let listener = UnixListener::bind(&path).ok()?;
        listener.set_nonblocking(true).ok()?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).ok()?;

        let (sender, receiver) = mpsc::channel::<Request>();
        let (stop, stopped) = mpsc::channel::<()>();

        thread::Builder::new()
            .name("batchdiff-control".into())
            .spawn(move || {
                loop {
                    if stopped.try_recv().is_ok() {
                        break;
                    }
                    let connection = match listener.accept() {
                        Ok((connection, _)) => connection,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(30));
                            continue;
                        }
                        Err(_) => break,
                    };
                    let _ = connection.set_read_timeout(Some(Duration::from_secs(3)));
                    let _ = connection.set_write_timeout(Some(Duration::from_secs(15)));
                    if let Some((command, mut stream)) = read_command(connection) {
                        let (reply, result) = mpsc::sync_channel(1);
                        if sender.send(Request { command, reply }).is_ok()
                            && let Ok(response) = result.recv_timeout(Duration::from_secs(20))
                            && let Ok(mut bytes) = serde_json::to_vec(&response)
                        {
                            bytes.push(b'\n');
                            let _ = stream.write_all(&bytes);
                        }
                    }
                }
            })
            .ok()?;

        Some(Self {
            receiver,
            path,
            stop,
        })
    }
}

fn read_command(stream: UnixStream) -> Option<(ControlCommand, UnixStream)> {
    let mut line = String::new();
    BufReader::new(stream.try_clone().ok()?)
        .read_line(&mut line)
        .ok()?;
    let command: ControlCommand = serde_json::from_str(line.trim()).ok()?;
    Some((command, stream))
}

pub fn send_command(command: ControlCommand) -> Result<serde_json::Value, String> {
    let path = socket_path()?;
    send_command_at(&path, command)
}

pub fn send_command_at(path: &Path, command: ControlCommand) -> Result<serde_json::Value, String> {
    let mut stream = UnixStream::connect(path).map_err(|_| {
        "Could not reach BatchDiff. Open BatchDiff · ONES first and try again.".to_string()
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    serde_json::to_writer(&mut stream, &command).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;

    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| format!("Failed to read BatchDiff response: {e}"))?;
    let reply: Reply =
        serde_json::from_str(&line).map_err(|e| format!("Invalid BatchDiff response: {e}"))?;
    if !reply.ok {
        return Err(reply
            .error
            .unwrap_or_else(|| "BatchDiff command failed".to_string()));
    }
    Ok(reply.result.unwrap_or(serde_json::Value::Null))
}

/// Resolve any path (repo root, subdirectory, or file inside a git repo/worktree)
/// into `(canonical_repo_root, optional_rel_file_path)`.
pub fn resolve_git_target(raw_path: &Path) -> Result<(PathBuf, Option<String>), String> {
    let expanded = if let Some(s) = raw_path.to_str() {
        expand_tilde(s)
    } else {
        raw_path.to_path_buf()
    };
    let canonical = fs::canonicalize(&expanded)
        .map_err(|_| format!("Path does not exist: {}", raw_path.display()))?;

    let (git_dir_arg, file_path) = if canonical.is_file() {
        let parent = canonical
            .parent()
            .ok_or_else(|| format!("Invalid file path: {}", canonical.display()))?;
        (parent.to_path_buf(), Some(canonical.clone()))
    } else {
        (canonical.clone(), None)
    };

    let output = ProcessCommand::new("git")
        .arg("-C")
        .arg(&git_dir_arg)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| format!("Failed to invoke git: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Not inside a Git repository or worktree: {}",
            raw_path.display()
        ));
    }

    let root_raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let root = fs::canonicalize(&root_raw).unwrap_or_else(|_| PathBuf::from(root_raw));
    let rel_file = file_path.and_then(|fp| {
        fp.strip_prefix(&root)
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
    });

    Ok((root, rel_file))
}

fn absolutize_arg_path(raw: &str) -> Result<PathBuf, String> {
    let expanded = expand_tilde(raw);
    if expanded.is_absolute() {
        Ok(expanded)
    } else {
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        Ok(cwd.join(expanded))
    }
}

const COMMANDS: &[(&str, &str, &str, &str)] = &[
    (
        "group",
        "list",
        "",
        "列出所有自定义分组（group_id、名称、仓库列表及是否已打开 Tab）。",
    ),
    (
        "group",
        "create",
        "--name <组名> [--repo <路径>...] [--scan <目录>] [--branch <分支或通配符>] [--dirty] [--upsert] [--open] [--no-focus]",
        "创建自定义分组。--repo 可多次传入（支持子目录或文件路径，自动归约到 git 根目录）；--branch 可按分支自动收录仓库；--upsert 同名幂等更新；--open 在主窗口打开成 Tab。",
    ),
    (
        "group",
        "add",
        "--group <ID或组名> [--repo <路径>...] [--scan <目录>] [--branch <分支或通配符>] [--dirty]",
        "向已有分组增量添加仓库（自动去重并刷新已打开的 Tab）。",
    ),
    (
        "group",
        "remove",
        "--group <ID或组名> [--repo <路径或仓库名>...] [--branch <分支或通配符>]",
        "从已有分组中移除指定仓库（--repo 支持传绝对/相对路径、子目录或仓库名如 ones-aip/ones22304513；也可按 --branch 批量移除）。",
    ),
    (
        "group",
        "rename",
        "--group <ID或组名> --name <新组名>",
        "重命名自定义分组。",
    ),
    (
        "group",
        "delete",
        "--group <ID或组名>",
        "删除自定义分组并关闭对应的已打开 Tab。",
    ),
    (
        "tab",
        "list",
        "",
        "列出当前主窗口打开的所有标签页（索引、类型、标题、激活状态、文件数）。",
    ),
    (
        "tab",
        "open",
        "(--group <ID或组名> | --batch <批次ID>) [--no-focus]",
        "打开或聚焦指定自定义分组或自动发现的迭代批次。--no-focus 在后台打开不抢占当前标签。",
    ),
    (
        "tab",
        "focus",
        "--tab <索引或ID>",
        "切换到指定标签页（支持 0-based 索引、group_id、batch_id 或标题）。",
    ),
    (
        "tab",
        "close",
        "--tab <索引或ID>",
        "关闭指定标签页。",
    ),
    (
        "open",
        "",
        "<仓库路径或文件路径> [--group <ID或组名>] [--no-focus]",
        "在 BatchDiff 中打开指定仓库或定位到具体文件的 Diff（若传 --group 则同步加入该分组）。",
    ),
    (
        "refresh",
        "",
        "",
        "立即刷新当前激活标签页的 Git 变更状态与 Diff。",
    ),
];

fn show_help(topic: &[String]) -> Result<(), String> {
    if topic.is_empty() {
        println!(
            "用法：batchdiff [仓库或文件路径]\n      batchdiff <group|tab|open|refresh|ping> [子命令] [选项]\n\n\
            batchdiff .        打开当前仓库或定位到指定文件\n\
            batchdiff group    管理自定义仓库分组（list / create / add / remove / rename / delete）\n\
            batchdiff tab      管理窗口标签页（list / open / focus / close）\n\
            batchdiff open     在窗口中打开仓库或具体文件\n\
            batchdiff refresh  立即刷新当前激活批次的 Diff\n\n\
            运行 batchdiff group --help 或 batchdiff tab --help 查看详细选项与示例。\n\
            所有管理命令均需先打开 BatchDiff · ONES 应用，并默认输出 JSON。"
        );
        return Ok(());
    }

    let family = topic[0].as_str();
    let sub_filter = topic.get(1).map(|s| s.as_str());
    let mut found = false;
    for &(cmd_family, name, options, description) in COMMANDS {
        if cmd_family == family && sub_filter.is_none_or(|s| name.is_empty() || s == name) {
            let invocation = if name.is_empty() {
                format!("batchdiff {cmd_family} {options}")
            } else {
                format!("batchdiff {cmd_family} {name} {options}")
            };
            println!("{} [--json]\n  {}\n", invocation.trim(), description);
            found = true;
        }
    }

    if !found {
        return Err(format!(
            "未知命令 '{}'。运行 batchdiff --help 查看用法。",
            topic.join(" ")
        ));
    }

    println!("管理命令通过本地私有 Unix socket 与运行中的 BatchDiff · ONES 通信，默认输出 JSON。");
    if family == "group" {
        println!(
            "\n示例：\n  \
            batchdiff group create --name 'P5056 交付物' --branch P5056 --dirty --upsert --open\n  \
            batchdiff group add --group 'P5056 交付物' --repo ~/Workspace/ones-project-api\n  \
            batchdiff group remove --group 'P5056 交付物' --repo ones-project-api\n  \
            batchdiff group list"
        );
    } else if family == "tab" {
        println!(
            "\n示例：\n  \
            batchdiff tab list\n  \
            batchdiff tab open --group 'P5056 交付物'\n  \
            batchdiff tab focus --tab 0"
        );
    }
    Ok(())
}

pub fn parse_cli_command(args: &[String]) -> Result<Option<ControlCommand>, String> {
    if args.is_empty() {
        show_help(&[])?;
        return Ok(None);
    }
    if let Some((first, topic)) = args.split_first()
        && first == "help"
    {
        show_help(topic)?;
        return Ok(None);
    }
    if let Some((flag, topic)) = args.split_last()
        && matches!(flag.as_str(), "--help" | "-h")
        && topic.len() <= 2
    {
        show_help(topic)?;
        return Ok(None);
    }

    match args[0].as_str() {
        "ping" => {
            if args.len() > 1 && args[1] != "--json" {
                return Err(format!("Unknown option: {}", args[1]));
            }
            Ok(Some(ControlCommand::Ping))
        }
        "refresh" => {
            if args.len() > 1 && args[1] != "--json" {
                return Err(format!("Unknown option: {}", args[1]));
            }
            Ok(Some(ControlCommand::Refresh))
        }
        "open" => parse_open_args(&args[1..]).map(Some),
        "group" => parse_group_args(&args[1..]).map(Some),
        "tab" => parse_tab_args(&args[1..]).map(Some),
        other if !other.starts_with('-') => {
            // Shorthand: `batchdiff .` or `batchdiff /path/to/repo`
            if args.len() > 1 {
                return Err("Usage: batchdiff <path> or batchdiff <group|tab|open|refresh> ...".into());
            }
            Ok(Some(ControlCommand::OpenPath {
                path: absolutize_arg_path(other)?,
                group: None,
                no_focus: false,
            }))
        }
        unknown => Err(format!(
            "Unknown command or option '{unknown}'. Run `batchdiff --help` for usage."
        )),
    }
}

fn parse_open_args(args: &[String]) -> Result<ControlCommand, String> {
    let mut path: Option<PathBuf> = None;
    let mut group: Option<String> = None;
    let mut no_focus = false;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "--group" => {
                let val = args
                    .get(idx + 1)
                    .ok_or_else(|| "--group requires a value".to_string())?;
                group = Some(val.clone());
                idx += 2;
            }
            "--no-focus" => {
                no_focus = true;
                idx += 1;
            }
            "--json" => {
                idx += 1;
            }
            opt if opt.starts_with('-') => return Err(format!("Unknown option: {opt}")),
            positional => {
                if path.is_some() {
                    return Err(format!("Unexpected extra argument: {positional}"));
                }
                path = Some(absolutize_arg_path(positional)?);
                idx += 1;
            }
        }
    }

    let path = match path {
        Some(p) => p,
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };

    Ok(ControlCommand::OpenPath {
        path,
        group,
        no_focus,
    })
}

fn parse_group_args(args: &[String]) -> Result<ControlCommand, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("Usage: batchdiff group <list|create|add|remove|rename|delete> ...".into());
    };

    let mut name: Option<String> = None;
    let mut group: Option<String> = None;
    let mut raw_repos: Vec<String> = Vec::new();
    let mut scan: Option<PathBuf> = None;
    let mut branch: Option<String> = None;
    let mut dirty_only = false;
    let mut upsert = false;
    let mut open = false;
    let mut no_focus = false;

    let mut idx = 0;
    while idx < rest.len() {
        match rest[idx].as_str() {
            "--name" | "--title" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| format!("{} requires a value", rest[idx]))?;
                name = Some(val.clone());
                idx += 2;
            }
            "--group" | "--id" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| format!("{} requires a value", rest[idx]))?;
                group = Some(val.clone());
                idx += 2;
            }
            "--repo" | "--path" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| format!("{} requires a value", rest[idx]))?;
                raw_repos.push(val.clone());
                idx += 2;
            }
            "--scan" | "--dir" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| format!("{} requires a value", rest[idx]))?;
                scan = Some(absolutize_arg_path(val)?);
                idx += 2;
            }
            "--branch" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| "--branch requires a value".to_string())?;
                branch = Some(val.clone());
                idx += 2;
            }
            "--dirty" => {
                dirty_only = true;
                idx += 1;
            }
            "--upsert" => {
                upsert = true;
                idx += 1;
            }
            "--open" => {
                open = true;
                idx += 1;
            }
            "--no-focus" => {
                no_focus = true;
                idx += 1;
            }
            "--json" => {
                idx += 1;
            }
            unknown => return Err(format!("Unknown option: {unknown}")),
        }
    }

    match sub.as_str() {
        "list" => Ok(ControlCommand::GroupList),
        "create" => {
            let name = name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--name is required".to_string())?;
            let repos = raw_repos
                .iter()
                .map(|s| absolutize_arg_path(s))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ControlCommand::GroupCreate {
                name,
                repos,
                scan,
                branch,
                dirty_only,
                upsert,
                open,
                no_focus,
            })
        }
        "add" => {
            let group = group
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--group is required".to_string())?;
            let repos = raw_repos
                .iter()
                .map(|s| absolutize_arg_path(s))
                .collect::<Result<Vec<_>, _>>()?;
            if repos.is_empty() && scan.is_none() && branch.is_none() && !dirty_only {
                return Err(
                    "Provide at least one --repo <path>, or --branch / --scan / --dirty to add repositories."
                        .to_string(),
                );
            }
            Ok(ControlCommand::GroupAdd {
                group,
                repos,
                scan,
                branch,
                dirty_only,
            })
        }
        "remove" => {
            let group = group
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--group is required".to_string())?;
            if raw_repos.is_empty() && branch.is_none() {
                return Err(
                    "Provide at least one --repo <path|name> or --branch <pattern> to remove."
                        .to_string(),
                );
            }
            // Preserve repo names (e.g. `ppm` or `ones-aip/ones22304513`) when not an existing filesystem path,
            // while absolutizing real paths (e.g. `.` or `./sub`) relative to caller's cwd.
            let repos = raw_repos
                .into_iter()
                .map(|raw| {
                    let abs = absolutize_arg_path(&raw)?;
                    if abs.exists() {
                        Ok(abs.display().to_string())
                    } else {
                        Ok(raw)
                    }
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(ControlCommand::GroupRemove {
                group,
                repos,
                branch,
            })
        }
        "rename" => {
            let group = group
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--group is required".to_string())?;
            let name = name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--name is required".to_string())?;
            Ok(ControlCommand::GroupRename { group, name })
        }
        "delete" => {
            let group = group
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--group is required".to_string())?;
            Ok(ControlCommand::GroupDelete { group })
        }
        _ => Err("Usage: batchdiff group <list|create|add|remove|rename|delete> ...".into()),
    }
}

fn parse_tab_args(args: &[String]) -> Result<ControlCommand, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("Usage: batchdiff tab <list|open|focus|close> ...".into());
    };

    let mut group: Option<String> = None;
    let mut batch: Option<String> = None;
    let mut tab: Option<String> = None;
    let mut no_focus = false;

    let mut idx = 0;
    while idx < rest.len() {
        match rest[idx].as_str() {
            "--group" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| "--group requires a value".to_string())?;
                group = Some(val.clone());
                idx += 2;
            }
            "--batch" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| "--batch requires a value".to_string())?;
                batch = Some(val.clone());
                idx += 2;
            }
            "--tab" => {
                let val = rest
                    .get(idx + 1)
                    .ok_or_else(|| "--tab requires a value".to_string())?;
                tab = Some(val.clone());
                idx += 2;
            }
            "--no-focus" => {
                no_focus = true;
                idx += 1;
            }
            "--json" => {
                idx += 1;
            }
            unknown => return Err(format!("Unknown option: {unknown}")),
        }
    }

    match sub.as_str() {
        "list" => Ok(ControlCommand::TabList),
        "open" => {
            if group.is_none() && batch.is_none() {
                return Err("Either --group <ID或组名> or --batch <批次ID> is required".to_string());
            }
            if group.is_some() && batch.is_some() {
                return Err("Specify only one of --group or --batch".to_string());
            }
            Ok(ControlCommand::TabOpen {
                group,
                batch,
                no_focus,
            })
        }
        "focus" => {
            let tab = tab
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--tab is required".to_string())?;
            Ok(ControlCommand::TabFocus { tab })
        }
        "close" => {
            let tab = tab
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "--tab is required".to_string())?;
            Ok(ControlCommand::TabClose { tab })
        }
        _ => Err("Usage: batchdiff tab <list|open|focus|close> ...".into()),
    }
}

pub fn run_cli(args: &[String]) -> Result<(), String> {
    let Some(command) = parse_cli_command(args)? else {
        return Ok(());
    };
    let result = send_command(command)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&result).unwrap_or_else(|_| "{}".to_string())
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_group_create_with_branch_dirty_upsert_open() {
        let args: Vec<String> = [
            "group",
            "create",
            "--name",
            "P5056 交付物",
            "--branch",
            "P5056*",
            "--dirty",
            "--upsert",
            "--open",
            "--no-focus",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let cmd = parse_cli_command(&args).unwrap().unwrap();
        assert_eq!(
            cmd,
            ControlCommand::GroupCreate {
                name: "P5056 交付物".to_string(),
                repos: vec![],
                scan: None,
                branch: Some("P5056*".to_string()),
                dirty_only: true,
                upsert: true,
                open: true,
                no_focus: true,
            }
        );
    }

    #[test]
    fn parses_tab_commands_and_shorthand_open() {
        let open_tab: Vec<String> = ["tab", "open", "--group", "核心后端", "--no-focus"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            parse_cli_command(&open_tab).unwrap().unwrap(),
            ControlCommand::TabOpen {
                group: Some("核心后端".to_string()),
                batch: None,
                no_focus: true,
            }
        );

        let shorthand: Vec<String> = vec!["/tmp".to_string()];
        assert_eq!(
            parse_cli_command(&shorthand).unwrap().unwrap(),
            ControlCommand::OpenPath {
                path: PathBuf::from("/tmp"),
                group: None,
                no_focus: false,
            }
        );

        let remove_by_name: Vec<String> = [
            "group",
            "remove",
            "--group",
            "P5056",
            "--repo",
            "ones-aip/ones22304513",
            "--branch",
            "old-*",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            parse_cli_command(&remove_by_name).unwrap().unwrap(),
            ControlCommand::GroupRemove {
                group: "P5056".to_string(),
                repos: vec!["ones-aip/ones22304513".to_string()],
                branch: Some("old-*".to_string()),
            }
        );
    }

    #[test]
    fn unix_socket_endpoint_round_trips_ping_and_error() {
        let dir = std::env::temp_dir().join(format!(
            "batchdiff-sock-test-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let sock = dir.join("control.sock");
        let endpoint = Endpoint::start_at(sock.clone()).expect("endpoint should bind");

        let server_sock = sock.clone();
        let handle = thread::spawn(move || {
            let res = send_command_at(&server_sock, ControlCommand::Ping).unwrap();
            assert_eq!(res["status"], "ok");
        });

        let req = endpoint
            .receiver
            .recv_timeout(Duration::from_secs(3))
            .expect("should receive ping");
        assert_eq!(req.command, ControlCommand::Ping);
        let _ = req
            .reply
            .send(Reply::success(serde_json::json!({ "status": "ok" })));
        handle.join().unwrap();

        drop(endpoint);
        assert!(!sock.exists(), "dropping endpoint should clean up socket file");
        let _ = fs::remove_dir_all(&dir);
    }
}
