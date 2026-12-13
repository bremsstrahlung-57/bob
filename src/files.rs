use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub key: String,
    pub dir: bool,
    pub hidden: bool,
    pub bytes: Option<u64>,
    pub modified: Option<std::time::SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Git,
    Kind,
    Modified,
    Size,
}

impl Sort {
    pub const COLUMNS: [(Self, &'static str); 5] = [
        (Self::Name, "Name"),
        (Self::Git, "Git"),
        (Self::Kind, "Type"),
        (Self::Modified, "Modified"),
        (Self::Size, "Size"),
    ];

    pub fn order(self, visible: &mut [usize], rows: &[Entry], repo: &Repo, descending: bool) {
        // Scans already return rows in ascending name order.
        if self == Self::Name && !descending {
            return;
        }
        visible.sort_unstable_by(|&left, &right| {
            let a = &rows[left];
            let b = &rows[right];
            b.dir
                .cmp(&a.dir)
                .then_with(|| {
                    let ordering = match self {
                        Self::Name => left.cmp(&right),
                        Self::Size => a.bytes.cmp(&b.bytes),
                        Self::Kind => extension(a).cmp(extension(b)),
                        Self::Modified => a.modified.cmp(&b.modified),
                        Self::Git => repo.changes.get(&a.name).cmp(&repo.changes.get(&b.name)),
                    };
                    if descending {
                        ordering.reverse()
                    } else {
                        ordering
                    }
                })
                .then(left.cmp(&right))
        });
    }
}

fn extension(row: &Entry) -> &str {
    if row.dir {
        return "";
    }
    Path::new(&row.key)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

pub fn scan(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut rows = Vec::new();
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
        rows.push(Entry {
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
        });
    }
    rows.sort_unstable_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(rows)
}

pub fn matching<'a>(
    rows: &'a [Entry],
    query: &'a str,
    hidden: bool,
    changes: Option<&'a Repo>,
) -> impl Iterator<Item = usize> + 'a {
    rows.iter()
        .enumerate()
        .filter(move |(_, r)| {
            (hidden || !r.hidden)
                && (query.is_empty() || r.key.contains(query))
                && changes.is_none_or(|repo| repo.changes.contains_key(&r.name))
        })
        .map(|(i, _)| i)
}

pub fn destination(parent: &Path, name: &str) -> io::Result<PathBuf> {
    if Path::new(name).file_name() != Some(name.as_ref())
        || name.is_empty()
        || cfg!(windows) && name.contains(':')
    {
        return Err(io::Error::other("Enter a single file or folder name"));
    }
    Ok(parent.join(name))
}

pub fn copy(source: &Path, target: &Path) -> io::Result<()> {
    if target
        .parent()
        .unwrap()
        .canonicalize()?
        .starts_with(source.canonicalize()?)
    {
        return Err(io::Error::other("Choose a destination outside the source"));
    }
    copy_item(source, target)
}

fn copy_item(source: &Path, target: &Path) -> io::Result<()> {
    let info = source.symlink_metadata()?;
    if info.is_dir() {
        fs::create_dir(target)?;
        for item in fs::read_dir(source)? {
            let item = item?;
            copy_item(&item.path(), &target.join(item.file_name()))?;
        }
    } else if info.is_file() {
        let mut input = fs::File::open(source)?;
        let mut output = fs::File::create_new(target)?;
        output.set_permissions(info.permissions())?;
        io::copy(&mut input, &mut output)?;
    } else {
        return Err(io::Error::other(format!(
            "Cannot copy link or special file {}",
            source.display()
        )));
    }
    Ok(())
}

#[derive(Default, Debug)]
pub struct Repo {
    pub root: Option<PathBuf>,
    pub branch: String,
    pub changes: HashMap<String, String>,
    pub deleted: usize,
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

pub fn status(folder: &Path) -> io::Result<Repo> {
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
