use super::*;
#[cfg(any(windows, target_os = "linux"))]
fn identify(
    path: &Path,
    before: &[trash::TrashItem],
    after: Vec<trash::TrashItem>,
) -> io::Result<trash::TrashItem> {
    let mut new = after.into_iter().filter(|item| {
        if before.contains(item) {
            return false;
        }
        if item.original_path() == path {
            return true;
        }
        // fixed: Shell expands short directory aliases such as RUNNER~1.
        cfg!(windows)
            && path.file_name() == Some(item.name.as_os_str())
            && path
                .parent()
                .and_then(|parent| parent.canonicalize().ok())
                .is_some_and(|parent| {
                    item.original_parent
                        .canonicalize()
                        .is_ok_and(|other| other == parent)
                })
    });
    match (new.next(), new.next()) {
        (Some(item), None) => Ok(item),
        _ => Err(io::Error::other(
            "Recycled. Restore manually because the new trash entry is ambiguous.",
        )),
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
#[test]
fn restore_only_unambiguous_new_item() {
    let parent = std::env::temp_dir();
    let path = parent.join("file");
    let item = |id: &str| trash::TrashItem {
        id: id.into(),
        name: "file".into(),
        original_parent: parent.clone(),
        time_deleted: 0,
    };
    let old = [item("first")];
    assert_eq!(
        identify(&path, &old, vec![item("first"), item("next")])
            .unwrap()
            .id,
        "next"
    );
    assert!(identify(&path, &old, vec![item("first")]).is_err());
    assert!(identify(&path, &old, vec![item("a"), item("b")]).is_err());
}

use super::history::{record, stamp};
use std::time::SystemTime;

pub struct Recycled {
    path: PathBuf,
    log: PathBuf,
    stamp: (u64, SystemTime),
    #[cfg(any(windows, target_os = "linux"))]
    item: Option<trash::TrashItem>,
}
pub fn recycle(path: &Path) -> io::Result<Recycled> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Cannot recycle a volume"))?;
    let log = parent.join(format!(
        ".bob-trash-{}-{}.log",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let stamp = stamp(path)?;
    fs::File::create_new(&log)?;
    let mut op = Recycled {
        path: path.to_owned(),
        log,
        stamp,
        #[cfg(any(windows, target_os = "linux"))]
        item: None,
    };
    op.redo()?;
    Ok(op)
}
impl Recycled {
    pub fn redo(&mut self) -> io::Result<()> {
        if stamp(&self.path)? != self.stamp {
            return Err(io::Error::other("File changed since restore"));
        }
        #[cfg(any(windows, target_os = "linux"))]
        let before = trash::os_limited::list().map_err(io::Error::other)?;
        record(&self.log, &format!("recycle {:?}", self.path))?;
        trash::delete(&self.path).map_err(io::Error::other)?;
        #[cfg(any(windows, target_os = "linux"))]
        {
            let after = trash::os_limited::list().map_err(io::Error::other)?;
            let item = identify(&self.path, &before, after)?;
            record(&self.log, &format!("recycled {:?}", item.id))?;
            self.item = Some(item);
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        record(&self.log, "recycled")?;
        Ok(())
    }
    pub fn undo(&mut self) -> io::Result<()> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let item = self
                .item
                .as_ref()
                .ok_or_else(|| io::Error::other("No trash entry"))?;
            if self.path.try_exists()? {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            record(&self.log, "restore")?;
            trash::os_limited::restore_all([item.clone()]).map_err(io::Error::other)?;
            self.stamp = stamp(&self.path)?;
            self.item = None;
            record(&self.log, "restored")
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        Err(io::Error::other("Restore this item in the system Trash"))
    }
}
