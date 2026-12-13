use notify::{
    Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{ModifyKind, RenameMode},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    time::Duration,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Refresh,
    From(PathBuf),
    To(PathBuf),
    Rename(PathBuf, PathBuf),
    Rescan,
    Stop,
}

pub struct Subscription {
    _watcher: RecommendedWatcher,
    events: Receiver<Change>,
    stop: Arc<AtomicBool>,
    overflow: Arc<AtomicBool>,
}
pub struct Cancel(SyncSender<Change>, Arc<AtomicBool>);
impl Drop for Cancel {
    fn drop(&mut self) {
        self.1.store(true, Ordering::Release);
        let _ = self.0.try_send(Change::Stop);
    }
}

pub fn subscribe(path: &Path) -> notify::Result<(Subscription, Cancel)> {
    let (tx, events) = mpsc::sync_channel(256);
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = Cancel(tx.clone(), stop.clone());
    let overflow = Arc::new(AtomicBool::new(false));
    let lost = overflow.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let change = match event {
            Ok(event) if event.need_rescan() => Change::Rescan,
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
            Ok(event)
                if matches!(
                    event.kind,
                    EventKind::Modify(ModifyKind::Name(RenameMode::Both))
                ) && event.paths.len() == 2 =>
            {
                Change::Rename(event.paths[0].clone(), event.paths[1].clone())
            }
            Ok(event)
                if matches!(
                    event.kind,
                    EventKind::Modify(ModifyKind::Name(RenameMode::From))
                ) && event.paths.len() == 1 =>
            {
                Change::From(event.paths[0].clone())
            }
            Ok(event)
                if matches!(
                    event.kind,
                    EventKind::Modify(ModifyKind::Name(RenameMode::To))
                ) && event.paths.len() == 1 =>
            {
                Change::To(event.paths[0].clone())
            }
            Ok(_) => Change::Refresh,
            Err(_) => Change::Rescan,
        };
        if tx.try_send(change).is_err() {
            lost.store(true, Ordering::Release);
        }
    })?;
    watcher.watch(path, RecursiveMode::NonRecursive)?;
    Ok((
        Subscription {
            _watcher: watcher,
            events,
            stop,
            overflow,
        },
        cancel,
    ))
}

fn merge(first: Change, second: Change) -> Change {
    match (first, second) {
        (Change::From(old), Change::To(new)) => Change::Rename(old, new),
        (Change::Rescan, _) | (_, Change::Rescan) => Change::Rescan,
        _ => Change::Refresh,
    }
}

impl Subscription {
    pub fn next_change(&self) -> Change {
        let Ok(mut change) = self.events.recv() else {
            return Change::Stop;
        };
        let deadline = std::time::Instant::now() + Duration::from_millis(75);
        while change != Change::Stop && !self.stop.load(Ordering::Acquire) {
            let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
                break;
            };
            match self.events.recv_timeout(left) {
                Ok(Change::Stop) | Err(RecvTimeoutError::Disconnected) => return Change::Stop,
                Ok(next) => change = merge(change, next),
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        if self.stop.load(Ordering::Acquire) {
            Change::Stop
        } else if self.overflow.swap(false, Ordering::AcqRel)
            || matches!(change, Change::From(_) | Change::To(_))
        {
            Change::Rescan
        } else {
            change
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn rename_pair_and_loss() {
        assert_eq!(
            merge(Change::From("a".into()), Change::To("b".into())),
            Change::Rename("a".into(), "b".into())
        );
        assert_eq!(merge(Change::Refresh, Change::Rescan), Change::Rescan);
    }
    #[test]
    fn create_rename_delete_and_stop() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("bob-watch-{}", std::process::id()));
        fs::create_dir(&root)?;
        let (watch, cancel) = subscribe(&root)?;
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            loop {
                let change = watch.next_change();
                let done = change == Change::Stop;
                if tx.send(change).is_err() || done {
                    break;
                }
            }
        });
        let next = || rx.recv_timeout(Duration::from_secs(10));
        let a = root.join("a");
        let b = root.join("b");
        fs::write(&a, "new")?;
        assert_ne!(next()?, Change::Stop);
        fs::rename(&a, &b)?;
        assert_ne!(next()?, Change::Stop);
        fs::remove_file(b)?;
        assert_ne!(next()?, Change::Stop);
        drop(cancel);
        while next()? != Change::Stop {}
        worker.join().unwrap();
        fs::remove_dir(root)?;
        Ok(())
    }
}
