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
fn verify_tree(
    source: &Path,
    target: &Path,
    check: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<()> {
    use io::Read;
    check()?;
    let a = source.symlink_metadata()?;
    let b = target.symlink_metadata()?;
    let changed = || io::Error::other("Source and destination differ");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if (a.file_attributes() | b.file_attributes()) & 0x400 != 0 {
            return Err(changed());
        }
    }
    if a.is_dir() && b.is_dir() {
        for entry in source.read_dir()? {
            let entry = entry?;
            verify_tree(&entry.path(), &target.join(entry.file_name()), check)?;
        }
        return Ok(());
    }
    if !a.is_file() || !b.is_file() || a.len() != b.len() {
        return Err(changed());
    }
    let mut left = fs::File::open(source)?;
    let mut right = fs::File::open(target)?;
    let mut first = vec![0; 256 * 1024];
    let mut second = vec![0; first.len()];
    loop {
        check()?;
        let n = left.read(&mut first)?;
        if n == 0 {
            return if right.read(&mut second)? == 0 {
                Ok(())
            } else {
                Err(changed())
            };
        }
        right.read_exact(&mut second[..n])?;
        if first[..n] != second[..n] {
            return Err(changed());
        }
    }
}
impl Operation {
    pub fn verify_copy(
        &self,
        source: &Path,
        check: &mut dyn FnMut() -> io::Result<()>,
    ) -> io::Result<()> {
        // fixed: editing a child can leave its parent folder timestamp unchanged.
        verify_tree(source, &self.target, check)
    }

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
        let intent = recovery::Intent::begin(self.log.parent().unwrap(), &self.target)?;
        if !undo
            && let Some(old) = &self.replaced
            && let Err(error) = rename(&self.target, old)
        {
            intent.finish()?;
            return Err(error);
        }
        if let Err(error) = rename(from, to) {
            if !undo && let Some(old) = &self.replaced {
                let error = rollback(error, old, &self.target);
                if self.target.try_exists()? {
                    intent.finish()?
                }
                return Err(error);
            }
            intent.finish()?;
            return Err(error);
        }
        if undo
            && let Some(old) = &self.replaced
            && let Err(error) = rename(old, &self.target)
        {
            let error = rollback(error, to, from);
            if self.target.try_exists()? {
                intent.finish()?
            }
            return Err(error);
        }
        self.undone = undo;
        record(&self.log, "complete")?;
        intent.finish()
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
    let intent = recovery::Intent::begin(&folder, &dest)?;
    #[cfg(test)]
    crate::crash::stop(0);
    let staged = folder.join("ready");
    if !cut {
        if let Err(error) = copy_item(source, &staged, progress) {
            if let Ok(meta) = staged.symlink_metadata() {
                if meta.is_dir() {
                    fs::remove_dir_all(&staged)?
                } else {
                    fs::remove_file(&staged)?
                }
            }
            record(&log, "cancelled")?;
            intent.finish()?;
            return Err(error);
        }
    }
    #[cfg(test)]
    crate::crash::stop(2);
    if let Some(old) = &replaced {
        if Some(stamp(&dest)?) != previous_stamp {
            return Err(io::Error::other(format!(
                "Destination changed. Inspect {}",
                folder.display()
            )));
        }
        rename(&dest, old)?;
    }
    #[cfg(test)]
    crate::crash::stop(3);
    if let Err(error) = rename(if cut { source } else { &staged }, &dest) {
        let error = if let Some(old) = &replaced {
            rollback(error, old, &dest)
        } else {
            error
        };
        if cut && (replaced.is_none() || dest.try_exists()?) {
            record(&log, "move not published")?;
            intent.finish()?;
        }
        return Err(io::Error::new(
            error.kind(),
            format!("{error}. Inspect {}", folder.display()),
        ));
    }
    #[cfg(test)]
    crate::crash::stop(4);
    let stamp = stamp(&dest)?;
    record(&log, "complete")?;
    intent.finish()?;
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
