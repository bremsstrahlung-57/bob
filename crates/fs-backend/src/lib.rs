use bob_core::{Entry, Repo};
use std::{fs, io, path::Path, process::Command};

#[cfg(windows)]
mod win32;
#[cfg(windows)]
pub use win32::{Drive, Win32, drives};

pub trait Backend: Send + Sync {
    /// Stop when the receiver returns false.
    fn visit(&self, folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()>;
}

pub struct Standard;

pub struct Mock(pub Vec<Entry>);

impl Backend for Mock {
    fn visit(&self, _: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()> {
        for row in &self.0 {
            if !emit(row.clone()) {
                break;
            }
        }
        Ok(())
    }
}

impl Backend for Standard {
    fn visit(&self, folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()> {
        for item in fs::read_dir(folder)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            let kind = item.file_type()?;
            let dir = kind.is_dir() || (kind.is_symlink() && item.path().is_dir());
            let metadata = item.metadata().ok();
            let hidden = name.starts_with('.');
            #[cfg(windows)]
            let hidden = {
                use std::os::windows::fs::MetadataExt;
                hidden
                    || metadata
                        .as_ref()
                        .is_some_and(|m| m.file_attributes() & 2 != 0)
            };
            if !emit(Entry {
                path: item.path(),
                key: name.to_lowercase(),
                name,
                dir,
                hidden,
                modified: metadata.as_ref().and_then(|m| m.modified().ok()),
                bytes: if kind.is_file() {
                    metadata.map(|m| m.len())
                } else {
                    None
                },
            }) {
                break;
            }
        }
        Ok(())
    }
}

pub fn scan(folder: &Path) -> io::Result<Vec<Entry>> {
    scan_with(default_backend(), folder)
}

pub fn default_backend() -> &'static dyn Backend {
    #[cfg(windows)]
    {
        &Win32
    }
    #[cfg(not(windows))]
    {
        &Standard
    }
}

pub fn scan_with(backend: &dyn Backend, folder: &Path) -> io::Result<Vec<Entry>> {
    let _scan = bob_core::trace::span("scan");
    let mut rows = Vec::new();
    backend.visit(folder, &mut |row| {
        rows.push(row);
        true
    })?;
    let _sort = bob_core::trace::span("sort");
    rows.sort_unstable_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(rows)
}

fn git(folder: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.current_dir(folder)
        .env("LC_ALL", "C")
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .args(args)
        .output()
}

fn checked_git(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = git(root, args)?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(out.stdout)
}

pub fn branches(root: &Path) -> io::Result<Vec<(String, bool)>> {
    let out = checked_git(
        root,
        &[
            "for-each-ref",
            "--sort=refname",
            "--sort=-HEAD",
            "--format=%(HEAD)%(refname:lstrip=2)",
            "refs/heads/",
        ],
    )?;
    let names = String::from_utf8(out).map_err(io::Error::other)?;
    Ok(names
        .lines()
        .filter(|line| line.len() > 1)
        .map(|line| (line[1..].to_owned(), line.starts_with('*')))
        .collect())
}

#[derive(Clone, Copy, PartialEq)]
pub enum BranchAction {
    Switch,
    Create,
    Delete,
}

pub fn change_branch(root: &Path, action: BranchAction, name: &str) -> io::Result<()> {
    if name.starts_with('-') || name.is_empty() || name == "HEAD" || name.contains("@{") {
        return Err(io::Error::other("Choose a valid local branch name"));
    }
    checked_git(root, &["check-ref-format", "--branch", name])?;
    match action {
        BranchAction::Create => {
            checked_git(root, &["switch", "--no-overwrite-ignore", "-c", name])?
        }
        BranchAction::Switch => checked_git(
            root,
            &["switch", "--no-overwrite-ignore", "--no-guess", "--", name],
        )?,
        BranchAction::Delete => checked_git(root, &["branch", "-d", "--", name])?,
    };
    Ok(())
}

pub fn status(folder: &Path) -> io::Result<Repo> {
    let _status = bob_core::trace::span("git");
    let prefix = git(folder, &["rev-parse", "--show-prefix"])?;
    if !prefix.status.success() {
        if String::from_utf8_lossy(&prefix.stderr).contains("not a git repository") {
            return Ok(Repo::default());
        }
        return Err(io::Error::other(
            String::from_utf8_lossy(&prefix.stderr).into_owned(),
        ));
    }
    let out = git(
        folder,
        // fixed: Git can collapse an entire untracked folder into one entry.
        &[
            "status",
            "--porcelain=v1",
            "-zb",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ],
    )?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let prefix = prefix.stdout.strip_suffix(b"\n").unwrap_or(&prefix.stdout);
    let mut repo = parse(&out.stdout, prefix);
    let depth = prefix.iter().filter(|&&b| b == b'/').count();
    repo.root = folder.ancestors().nth(depth).map(Path::to_owned);
    Ok(repo)
}

fn parse(data: &[u8], prefix: &[u8]) -> Repo {
    let mut repo = Repo::default();
    for line in data.split(|&b| b == 0).filter(|l| l.len() > 3) {
        let code = &line[..2];
        if code == b"##" {
            repo.branch = String::from_utf8_lossy(&line[3..]).into_owned();
            continue;
        }
        let Some(path) = line[3..].strip_prefix(prefix) else {
            continue;
        };
        let name = String::from_utf8_lossy(path.split(|&b| b == b'/').next().unwrap()).into_owned();
        let label = match code {
            b"??" => "Untracked",
            b"AA" | b"DD" | b"UU" | b"AU" | b"UA" | b"UD" | b"DU" => "Conflict",
            _ if code.contains(&b'D') => {
                repo.deleted += 1;
                "Deleted"
            }
            _ if code[1] == b' ' => "Staged",
            _ if code[0] != b' ' => "Partial",
            _ => "Modified",
        };
        repo.changes
            .entry(name)
            .and_modify(|old| {
                if old != label {
                    *old = "Mixed".into()
                }
            })
            .or_insert_with(|| label.into());
    }
    repo
}
