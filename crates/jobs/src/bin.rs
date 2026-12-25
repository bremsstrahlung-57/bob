use std::{
    collections::{HashMap, HashSet},
    io,
};
use trash::{TrashItem, TrashItemSize, os_limited};

#[derive(Clone)]
pub struct Deleted {
    item: TrashItem,
    pub name: String,
    pub location: String,
    size: Option<TrashItemSize>,
}

impl Deleted {
    pub fn deleted(&self) -> i64 {
        self.item.time_deleted
    }
    pub fn folder(&self) -> bool {
        matches!(self.size, Some(TrashItemSize::Entries(_)))
    }
    pub fn bytes(&self) -> Option<u64> {
        self.size.and_then(|s| s.size())
    }
}

fn snapshot() -> io::Result<Vec<TrashItem>> {
    os_limited::list().map_err(io::Error::other)
}

pub fn list() -> io::Result<Vec<Deleted>> {
    Ok(snapshot()?
        .into_iter()
        .map(|item| {
            let size = os_limited::metadata(&item).ok().map(|m| m.size);
            Deleted {
                name: item.name.to_string_lossy().into_owned(),
                location: item.original_parent.display().to_string(),
                size,
                item,
            }
        })
        .collect())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Restore,
    Delete,
    Empty,
}

fn validate(items: &[Deleted], now: Vec<TrashItem>, action: Action) -> io::Result<()> {
    let mut current: HashMap<_, _> = now.into_iter().map(|i| (i.id.clone(), i)).collect();
    let mut destinations = HashSet::new();
    for row in items {
        let item = &row.item;
        if !current.remove(&item.id).is_some_and(|i| {
            i.time_deleted == item.time_deleted && i.original_path() == item.original_path()
        }) {
            return Err(io::Error::other(
                "Recycle Bin changed. Review the refreshed list.",
            ));
        }
        if action == Action::Restore {
            let path = item.original_path();
            if !destinations.insert(path.to_string_lossy().to_lowercase()) {
                return Err(io::Error::other(
                    "Select only one version of each item to restore.",
                ));
            }
            match path.symlink_metadata() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "Already exists: {}",
                        path.display()
                    )));
                }
            }
        }
    }
    Ok(())
}

pub fn apply(items: Vec<Deleted>, action: Action) -> io::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    // fixed: restrict even Empty to the exact shell identities confirmed in Bob.
    validate(&items, snapshot()?, action)?;
    let targets = items.iter().map(|row| row.item.clone());
    match action {
        Action::Restore => os_limited::restore_all(targets),
        Action::Delete | Action::Empty => os_limited::purge_all(targets),
    }
    .map_err(io::Error::other)?;
    let remaining: HashSet<_> = snapshot()?.into_iter().map(|i| i.id).collect();
    if items.iter().any(|row| remaining.contains(&row.item.id)) {
        return Err(io::Error::other(
            "Windows could not process every item. Review the refreshed list.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_replaced_or_duplicate_targets() {
        let item = TrashItem {
            id: "first".into(),
            name: "sample".into(),
            original_parent: std::env::temp_dir().join("bob-bin-validation"),
            time_deleted: 1,
        };
        let row = Deleted {
            item: item.clone(),
            name: "sample".into(),
            location: String::new(),
            size: None,
        };
        let mut other = item.clone();
        other.id = "second".into();
        assert!(
            validate(
                std::slice::from_ref(&row),
                vec![other.clone()],
                Action::Delete
            )
            .is_err()
        );
        let mut newer = item.clone();
        newer.time_deleted += 1;
        assert!(validate(std::slice::from_ref(&row), vec![newer], Action::Empty).is_err());
        let second = Deleted {
            item: other.clone(),
            ..row.clone()
        };
        assert!(validate(&[row, second], vec![other, item], Action::Restore).is_err());
    }

    #[test]
    #[ignore = "uses disposable files in the Windows Recycle Bin"]
    fn round_trip() {
        let root = std::env::temp_dir().join(format!(
            "bob-bin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("check.txt");
        let folder = root.join("check-folder");
        std::fs::write(&file, "test").unwrap();
        std::fs::create_dir(&folder).unwrap();
        let previous: HashSet<_> = snapshot().unwrap().into_iter().map(|i| i.id).collect();
        trash::delete(&file).unwrap();
        trash::delete(&folder).unwrap();
        let mut own: Vec<_> = list()
            .unwrap()
            .into_iter()
            .filter(|r| {
                !previous.contains(&r.item.id)
                    && r.item.original_parent.canonicalize().ok().as_ref()
                        == Some(&root.canonicalize().unwrap())
            })
            .collect();
        assert_eq!(own.len(), 2);
        own.sort_by_key(|r| r.folder());
        let dir = own.pop().unwrap();
        assert!(dir.folder() && dir.deleted() > 0);
        assert_eq!(own[0].bytes(), Some(4));
        std::fs::write(&file, "keep").unwrap();
        assert!(apply(own.clone(), Action::Restore).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"keep");
        std::fs::remove_file(&file).unwrap();
        apply(own, Action::Restore).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"test");
        apply(vec![dir], Action::Delete).unwrap();
        // Keep the Empty test scoped to the single entry created by this fixture.
        trash::delete(&file).unwrap();
        let isolated: Vec<_> = list()
            .unwrap()
            .into_iter()
            .filter(|r| {
                !previous.contains(&r.item.id)
                    && r.name == "check.txt"
                    && r.item.original_parent.canonicalize().ok().as_ref()
                        == Some(&root.canonicalize().unwrap())
            })
            .collect();
        assert_eq!(isolated.len(), 1);
        apply(isolated, Action::Empty).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
