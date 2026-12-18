use super::*;
use std::{io::Write, time::SystemTime};

#[derive(Clone, Copy, PartialEq)]
pub enum Conflict {
    Stop,
    KeepBoth,
    Replace,
}

pub struct Operation {
    target: PathBuf,
    back: PathBuf,
    replaced: Option<PathBuf>,
    previous_stamp: Option<(u64, SystemTime)>,
    log: PathBuf,
    stamp: (u64, SystemTime),
    undone: bool,
}
pub(super) fn stamp(path: &Path) -> io::Result<(u64, SystemTime)> {
    let m = path.symlink_metadata()?;
    Ok((m.len(), m.modified()?))
}
pub(super) fn record(path: &Path, message: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().append(true).open(path)?;
    writeln!(file, "{message}")?;
    file.sync_all()
}
fn rollback(original: io::Error, from: &Path, to: &Path) -> io::Error {
    match rename(from, to) {
        Ok(()) => original,
        Err(error) => io::Error::other(format!(
            "{original}. Restore {} manually: {error}",
            from.display()
        )),
    }
}
impl Operation {
    pub fn undo(&mut self) -> io::Result<()> {
        self.change(true)
    }
    pub fn redo(&mut self) -> io::Result<()> {
        self.change(false)
    }
    fn change(&mut self, undo: bool) -> io::Result<()> {
        if self.undone == undo {
            return Err(io::Error::other("History already applied"));
        }
        let (from, to) = if undo {
            (&self.target, &self.back)
        } else {
            (&self.back, &self.target)
        };
        if stamp(from)? != self.stamp {
            return Err(io::Error::other("Item changed since transfer"));
        }
        if let Some(old) = &self.replaced {
            let previous = if undo { old } else { &self.target };
            if Some(stamp(previous)?) != self.previous_stamp {
                return Err(io::Error::other("Previous destination has changed"));
            }
        }
        record(&self.log, if undo { "undo" } else { "redo" })?;
        if !undo && let Some(old) = &self.replaced {
            rename(&self.target, old)?;
        }
        if let Err(error) = rename(from, to) {
            if !undo && let Some(old) = &self.replaced {
                return Err(rollback(error, old, &self.target));
            }
            return Err(error);
        }
        if undo
            && let Some(old) = &self.replaced
            && let Err(error) = rename(old, &self.target)
        {
            return Err(rollback(error, to, from));
        }
        self.undone = undo;
        record(&self.log, "complete")
    }
}
pub fn transfer(
    source: &Path,
    target: &Path,
    cut: bool,
    policy: Conflict,
    progress: &mut Progress<'_>,
) -> io::Result<Operation> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("Missing destination folder"))?
        .canonicalize()?;
    let canonical = source.canonicalize()?;
    if parent.starts_with(&canonical) {
        return Err(io::Error::other("Destination inside source"));
    }
    let mut dest = target.to_owned();
    let mut replace = false;
    if dest.try_exists()? {
        match policy {
            Conflict::Stop => return Err(io::ErrorKind::AlreadyExists.into()),
            Conflict::KeepBoth => {
                let stem = target
                    .file_stem()
                    .ok_or_else(|| io::Error::other("Invalid name"))?;
                for i in 2.. {
                    let mut name = stem.to_owned();
                    name.push(format!(" ({i})"));
                    if let Some(ext) = target.extension() {
                        name.push(".");
                        name.push(ext)
                    }
                    dest = parent.join(name);
                    if !dest.try_exists()? {
                        break;
                    }
                }
            }
            Conflict::Replace => {
                if canonical.starts_with(dest.canonicalize()?) {
                    return Err(io::Error::other("Cannot replace source or its parent"));
                }
                replace = true;
            }
        }
    }
    let folder = parent.join(format!(
        ".bob-history-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&folder)?;
    let log = folder.join("journal");
    fs::File::create_new(&log)?;
    let back = if cut {
        source.to_owned()
    } else {
        folder.join("copy")
    };
    let replaced = replace.then(|| folder.join("previous"));
    let previous_stamp = if replace { Some(stamp(&dest)?) } else { None };
    record(
        &log,
        &format!("transfer cut={cut} from={source:?} to={dest:?} previous={replaced:?}"),
    )?;
    let staged = folder.join("ready");
    if !cut {
        copy_with(source, &staged, progress)?;
    }
    if let Some(old) = &replaced {
        if Some(stamp(&dest)?) != previous_stamp {
            return Err(io::Error::other(format!(
                "Destination changed. Inspect {}",
                folder.display()
            )));
        }
        rename(&dest, old)?;
    }
    if let Err(error) = rename(if cut { source } else { &staged }, &dest) {
        let error = if let Some(old) = &replaced {
            rollback(error, old, &dest)
        } else {
            error
        };
        return Err(io::Error::new(
            error.kind(),
            format!("{error}. Inspect {}", folder.display()),
        ));
    }
    let stamp = stamp(&dest)?;
    record(&log, "complete")?;
    Ok(Operation {
        target: dest,
        back,
        replaced,
        previous_stamp,
        log,
        stamp,
        undone: false,
    })
}
