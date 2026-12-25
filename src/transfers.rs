use super::*;
use async_channel::{Receiver, Sender};
use bob_jobs::{Conflict, Operation};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

struct Batch {
    paths: Vec<PathBuf>,
    cut: bool,
    folder: Option<PathBuf>,
}
#[derive(Default)]
pub(super) struct Transfers {
    waiting: VecDeque<Batch>,
    running: VecDeque<Job>,
    next_id: u64,
    undo: Vec<History>,
    redo: Vec<History>,
}
pub(super) struct Job {
    id: u64,
    control: Sender<&'static str>,
    pub conflict: bool,
    pub locked: bool,
    pub paused: bool,
    pub all: bool,
    pub progress: String,
}
enum History {
    Transfer(Operation),
    Trash(bob_jobs::Recycled),
}
enum Event {
    Progress(String),
    Conflict(String),
    Locked(String),
    Completed(History),
    End(io::Result<usize>),
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "Cancelled")
}
fn checkpoint(rx: &Receiver<&str>) -> io::Result<()> {
    loop {
        match rx.try_recv() {
            Ok("cancel") | Err(async_channel::TryRecvError::Closed) => return Err(cancelled()),
            Ok("pause") => {
                if rx.recv_blocking() != Ok("resume") {
                    return Err(cancelled());
                }
            }
            Err(async_channel::TryRecvError::Empty) => return Ok(()),
            _ => {}
        }
    }
}
fn run(batch: Batch, events: &Sender<Event>, control: &Receiver<&str>) -> io::Result<usize> {
    let mut policy = None;
    let mut skipped = 0;
    let n = batch.paths.len();
    'items: for (i, path) in batch.paths.into_iter().enumerate() {
        checkpoint(control)?;
        let Some(folder) = &batch.folder else {
            let op = bob_jobs::recycle(&path)?;
            events
                .send_blocking(Event::Completed(History::Trash(op)))
                .map_err(|_| cancelled())?;
            continue;
        };
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::other("Cannot paste a volume"))?;
        let dest = folder.join(name);
        let mut action = Conflict::Stop;
        if dest.try_exists()? {
            let choice = if let Some(p) = policy {
                p
            } else {
                events
                    .send_blocking(Event::Conflict(format!(
                        "Already exists · {}",
                        dest.display()
                    )))
                    .map_err(|_| cancelled())?;
                let mut choice = control.recv_blocking().map_err(|_| cancelled())?;
                while matches!(choice, "pause" | "resume") {
                    choice = control.recv_blocking().map_err(|_| cancelled())?;
                }
                if let Some(p) = choice.strip_suffix("-all") {
                    policy = Some(p);
                    p
                } else {
                    choice
                }
            };
            action = match choice {
                "skip" => {
                    skipped += 1;
                    continue;
                }
                "both" => Conflict::KeepBoth,
                "replace" => Conflict::Replace,
                _ => return Err(cancelled()),
            };
        }
        let mut start = Instant::now();
        let mut last = None;
        let mut progress = |done: u64, total: u64| {
            checkpoint(control)?;
            if done == 0 {
                start = Instant::now();
            }
            if last.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(100)) {
                last = Some(Instant::now());
                let speed = done as f64 / start.elapsed().as_secs_f64().max(0.001);
                let eta = if speed > 0. {
                    format!(" · {:.0}s left", total.saturating_sub(done) as f64 / speed)
                } else {
                    String::new()
                };
                let _ = events.try_send(Event::Progress(format!(
                    "{}/{n} · {} / {} · {}/s{eta} · {}",
                    i + 1,
                    size_label(done),
                    size_label(total),
                    size_label(speed as u64),
                    name.to_string_lossy()
                )));
            }
            Ok(())
        };
        let source_stamp = if batch.cut {
            Some(path.symlink_metadata()?.modified()?)
        } else {
            None
        };
        let (op, across) = loop {
            let transfer = bob_jobs::transfer(&path, &dest, batch.cut, action, &mut progress);
            let across = batch.cut
                && transfer
                    .as_ref()
                    .is_err_and(|e| e.kind() == io::ErrorKind::CrossesDevices);
            let result = if across {
                bob_jobs::transfer(&path, &dest, false, action, &mut progress)
            } else {
                transfer
            };
            match result {
                Ok(op) => break (op, across),
                Err(e)
                    if cfg!(windows)
                        && matches!(e.raw_os_error(), Some(32 | 33))
                        && !dest.try_exists()? =>
                {
                    events
                        .send_blocking(Event::Locked(format!("File in use · {}", path.display())))
                        .map_err(|_| cancelled())?;
                    match control.recv_blocking() {
                        Ok("retry") => continue,
                        Ok("skip") => {
                            skipped += 1;
                            continue 'items;
                        }
                        _ => return Err(cancelled()),
                    }
                }
                Err(e) => return Err(io::Error::other(format!("{} · {e}", path.display()))),
            }
        };
        let verification = if across {
            op.verify_copy(&path, &mut || checkpoint(control))
        } else {
            Ok(())
        };
        events
            .send_blocking(Event::Completed(History::Transfer(op)))
            .map_err(|_| cancelled())?;
        if across {
            verification
                .map_err(|e| io::Error::other(format!("Copy finished. Source retained: {e}")))?;
            checkpoint(control)?;
            if Some(path.symlink_metadata()?.modified()?) != source_stamp {
                return Err(io::Error::other("Copy finished. Changed source retained."));
            }
            let recycled = bob_jobs::recycle(&path).map_err(|e| {
                io::Error::other(format!("Copy finished. Check source and Trash: {e}"))
            })?;
            events
                .send_blocking(Event::Completed(History::Trash(recycled)))
                .map_err(|_| cancelled())?;
        }
    }
    Ok(skipped)
}

impl Browser {
    pub(super) fn queue_trash(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.transfers.waiting.push_back(Batch {
            paths,
            cut: false,
            folder: None,
        });
        self.next_transfer(cx);
    }
    pub(super) fn paste(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        #[cfg(not(windows))]
        let selection = self.clipboard.clone().unwrap();
        #[cfg(not(windows))]
        if selection.1 {
            self.clipboard = None;
        }
        let read = cx.background_executor().spawn(async move {
            #[cfg(windows)]
            {
                shell::clipboard::read().map_err(io::Error::other)
            }
            #[cfg(not(windows))]
            {
                Ok::<_, io::Error>(selection)
            }
        });
        cx.spawn(async move |view, cx| {
            let result = read.await;
            _ = view.update(cx, |this, cx| {
                match result {
                    Ok((paths, cut)) if !paths.is_empty() => {
                        this.transfers.waiting.push_back(Batch {
                            paths,
                            cut,
                            folder: Some(folder),
                        });
                        this.next_transfer(cx);
                    }
                    _ => this.message = "No readable file list on clipboard".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn next_transfer(&mut self, cx: &mut Context<Self>) {
        if self.busy && !self.transfers.active() {
            return;
        }
        let Some(batch) = self.transfers.waiting.pop_front() else {
            return;
        };
        self.busy = true;
        let (tx, rx) = async_channel::bounded(4);
        let (control, commands) = async_channel::unbounded();
        let id = self.transfers.next_id;
        self.transfers.next_id += 1;
        self.transfers.running.push_back(Job {
            id,
            control,
            progress: "Waiting for disk…".into(),
            paused: false,
            conflict: false,
            locked: false,
            all: false,
        });
        cx.background_executor()
            .spawn(async move {
                std::thread::spawn(move || {
                    let devices = bob_jobs::device::reserve(
                        batch
                            .paths
                            .iter()
                            .chain(batch.folder.iter())
                            .map(PathBuf::as_path),
                        || checkpoint(&commands),
                    );
                    let result = devices.and_then(|_guard| run(batch, &tx, &commands));
                    let _ = tx.send_blocking(Event::End(result));
                });
            })
            .detach();
        cx.spawn(async move |view, cx| {
            let mut completed = Vec::new();
            while let Ok(event) = rx.recv().await {
                if view
                    .update(cx, |this, cx| {
                        let jobs = &mut this.transfers;
                        let index = jobs.running.iter().position(|job| job.id == id).unwrap();
                        let job = &mut jobs.running[index];
                        let locked = matches!(&event, Event::Locked(_));
                        match event {
                            Event::Progress(text) => job.progress = text,
                            Event::Conflict(text) | Event::Locked(text) => {
                                job.locked = locked;
                                job.progress = text;
                                job.conflict = true;
                                // fixed: a later job can hold a disk that the first job is waiting for.
                                if !jobs.running[0].conflict {
                                    let blocked = jobs.running.remove(index).unwrap();
                                    jobs.running.push_front(blocked);
                                }
                            }
                            Event::Completed(op) => completed.push(op),
                            Event::End(result) => {
                                jobs.running.remove(index);
                                if !completed.is_empty() {
                                    jobs.undo.append(&mut completed);
                                    jobs.redo.clear();
                                }
                                this.busy = jobs.active();
                                this.message = match result {
                                    Ok(0) => "Done".into(),
                                    Ok(n) => format!("{n} skipped"),
                                    Err(e) => e.to_string(),
                                };
                                if !this.busy {
                                    #[cfg(windows)]
                                    this.refresh_drives(cx);
                                    this.reload(cx);
                                }
                                this.next_transfer(cx);
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn history(&mut self, undo: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let stack = if undo {
            &mut self.transfers.undo
        } else {
            &mut self.transfers.redo
        };
        let Some(mut op) = stack.pop() else { return };
        self.busy = true;
        let work = cx.background_executor().spawn(async move {
            let result = match &mut op {
                History::Transfer(x) => {
                    if undo {
                        x.undo()
                    } else {
                        x.redo()
                    }
                }
                History::Trash(x) => {
                    let mut change = || if undo { x.undo() } else { x.redo() };
                    // fixed: GPUI's Windows workers use a different COM apartment than trash.
                    #[cfg(windows)]
                    {
                        std::thread::scope(|s| {
                            s.spawn(&mut change).join().unwrap_or_else(|_| {
                                Err(io::Error::other("Recycle Bin worker stopped unexpectedly"))
                            })
                        })
                    }
                    #[cfg(not(windows))]
                    {
                        change()
                    }
                }
            };
            (op, result)
        });
        cx.spawn(async move |view, cx| {
            let (op, result) = work.await;
            _ = view.update(cx, |this, cx| {
                if undo == result.is_ok() {
                    this.transfers.redo.push(op)
                } else {
                    this.transfers.undo.push(op)
                }
                this.busy = false;
                this.message = result
                    .err()
                    .map_or_else(|| "Done".into(), |e| e.to_string());
                #[cfg(windows)]
                this.refresh_drives(cx);
                this.reload(cx);
                this.next_transfer(cx);
            });
        })
        .detach();
    }
}
impl Transfers {
    pub(super) fn active(&self) -> bool {
        !self.running.is_empty()
    }
    pub(super) fn foreground(&self) -> Option<&Job> {
        self.running.front()
    }
    pub(super) fn status(&self) -> String {
        format!(
            "{} jobs · {}",
            self.running.len() + self.waiting.len(),
            self.running[0].progress
        )
    }
    pub(super) fn command(&mut self, key: &str) -> bool {
        let Some(job) = self.running.front_mut() else {
            return false;
        };
        let tx = &job.control;
        let action = match key {
            "pause-job" => {
                job.paused = !job.paused;
                if job.paused { "pause" } else { "resume" }
            }
            "cancel-job" => "cancel",
            "apply-all" => {
                job.all = !job.all;
                return true;
            }
            "retry" if job.locked => "retry",
            "skip" if job.locked => "skip",
            "skip" if job.conflict => {
                if job.all {
                    "skip-all"
                } else {
                    "skip"
                }
            }
            "both" if job.conflict => {
                if job.all {
                    "both-all"
                } else {
                    "both"
                }
            }
            "replace" if job.conflict => {
                if job.all {
                    "replace-all"
                } else {
                    "replace"
                }
            }
            _ => return false,
        };
        job.conflict = false;
        job.locked = false;
        let _ = tx.try_send(action);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch, Event, checkpoint, run};
    use std::{fs, io};
    #[test]
    fn pause_resume_cancel() {
        let (tx, rx) = async_channel::unbounded();
        tx.try_send("pause").unwrap();
        tx.try_send("resume").unwrap();
        checkpoint(&rx).unwrap();
        tx.try_send("pause").unwrap();
        tx.try_send("cancel").unwrap();
        assert_eq!(
            checkpoint(&rx).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }

    #[cfg(windows)]
    #[test]
    fn locked_source_can_retry_or_skip() {
        use std::os::windows::fs::OpenOptionsExt;
        for choice in ["skip", "retry"] {
            let root =
                std::env::temp_dir().join(format!("bob-lock-{}-{choice}", std::process::id()));
            fs::create_dir(&root).unwrap();
            let folder = root.join("out");
            fs::create_dir(&folder).unwrap();
            let source = root.join("file");
            fs::write(&source, "contents").unwrap();
            let lock = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&source)
                .unwrap();
            let batch = Batch {
                paths: vec![source],
                folder: Some(folder.clone()),
                cut: false,
            };
            let (tx, rx) = async_channel::unbounded();
            let (reply, control) = async_channel::unbounded();
            let worker = std::thread::spawn(move || run(batch, &tx, &control));
            while let Ok(event) = rx.recv_blocking() {
                if matches!(event, Event::Locked(_)) {
                    break;
                }
            }
            drop(lock);
            if reply.send_blocking(choice).is_err() {
                panic!("No lock event: {:?}", worker.join().unwrap())
            }
            assert_eq!(
                worker.join().unwrap().unwrap(),
                usize::from(choice == "skip")
            );
            assert_eq!(folder.join("file").exists(), choice == "retry");
            fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn keep_both_applies_to_entire_batch() {
        let root = std::env::temp_dir().join(format!("bob-queue-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let folder = root.join("out");
        fs::create_dir(&folder).unwrap();
        let paths = ["a.txt", "b.txt"].map(|name| {
            let source = root.join(name);
            fs::write(&source, "new").unwrap();
            fs::write(folder.join(name), "old").unwrap();
            source
        });
        let (tx, rx) = async_channel::unbounded();
        let (reply, control) = async_channel::unbounded();

        let batch = Batch {
            paths: paths.to_vec(),
            folder: Some(folder.clone()),
            cut: false,
        };
        let worker = std::thread::spawn(move || run(batch, &tx, &control));
        assert!(matches!(rx.recv_blocking().unwrap(), Event::Conflict(_)));
        reply.try_send("both-all").unwrap();
        while let Ok(event) = rx.recv_blocking() {
            if matches!(event, Event::Conflict(_)) {
                reply.try_send("cancel").unwrap();
            }
        }
        assert_eq!(worker.join().unwrap().unwrap(), 0);
        for stem in ["a", "b"] {
            assert_eq!(
                fs::read(folder.join(format!("{stem}.txt"))).unwrap(),
                b"old"
            );
            assert_eq!(
                fs::read(folder.join(format!("{stem} (2).txt"))).unwrap(),
                b"new"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}
