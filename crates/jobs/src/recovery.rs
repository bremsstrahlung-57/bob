use super::*;
use std::io::{Read, Write};

fn root() -> io::Result<PathBuf> {
    let base = std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .ok_or_else(|| io::Error::other("Missing user data directory"))?;
    Ok(PathBuf::from(base).join(".bob/pending"))
}

pub(crate) struct Intent {
    _file: fs::File,
    path: PathBuf,
}

impl Intent {
    pub fn begin(folder: &Path, dest: &Path) -> io::Result<Self> {
        let dir = root()?;
        fs::create_dir_all(&dir)?;
        let path = dir.join(folder.file_name().unwrap());
        let mut file = fs::File::create_new(&path)?;
        file.lock()?;
        let target = folder.parent().unwrap().join(dest.file_name().unwrap());
        let text = target
            .to_str()
            .ok_or_else(|| io::Error::other("Destination cannot be recorded"))?;
        file.write_all(text.as_bytes())?;
        file.write_all(&[0])?;
        file.sync_all()?;
        Ok(Self { _file: file, path })
    }
    pub fn finish(self) -> io::Result<()> {
        fs::remove_file(self.path)
    }
}

fn recover_one(path: PathBuf) -> io::Result<()> {
    let name = path.file_name().unwrap().to_owned();
    if !name.to_string_lossy().starts_with(".bob-history-") || !path.symlink_metadata()?.is_file() {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new().read(true).write(true).open(&path)?;
    match file.try_lock() {
        Ok(()) => (),
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(fs::TryLockError::Error(error)) => return Err(error),
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let Some(text) = text.strip_suffix('\0') else {
        return Ok(());
    };
    let dest = Path::new(text);
    let parent = dest
        .parent()
        .filter(|_| dest.is_absolute())
        .ok_or_else(|| io::Error::other("Invalid intent"))?;
    let folder = parent.join(name);
    let meta = folder.symlink_metadata()?;
    if !meta.is_dir() || folder.canonicalize()? != folder {
        return Err(io::Error::other("History directory changed"));
    }
    let log = folder.join("journal");
    if !log.symlink_metadata()?.is_file() {
        return Err(io::Error::other("Invalid transfer journal"));
    }
    let previous = folder.join("previous");
    let ready = folder.join("ready");
    if previous.try_exists()? && !dest.try_exists()? {
        rename(&previous, dest)?;
    }
    // Only discard private staging. A published copy and any replaced item are retained.
    match ready.symlink_metadata() {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(&ready)?,
        Ok(_) => fs::remove_file(&ready)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    history::record(
        &log,
        if dest.try_exists()? {
            "recovered destination present"
        } else {
            "recovered unpublished"
        },
    )?;
    Intent { _file: file, path }.finish()
}

pub fn recover() -> io::Result<()> {
    let dir = match root()?.read_dir() {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut failure = None;
    for item in dir {
        if let Err(error) = item.map(|entry| entry.path()).and_then(recover_one) {
            failure = Some(error)
        }
    }
    failure.map_or(Ok(()), Err)
}
