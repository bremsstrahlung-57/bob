use bob_core::Repo;
use bob_fs_backend::{scan, status};
use bob_jobs::{copy, destination};
use bob_model::{Sort, matching};
use std::{fs, path::PathBuf, process::Command};

#[cfg(windows)]
fn powershell() -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new("powershell.exe");
    // fixed: isolate fixture setup from console interrupts during concurrent tests.
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    command.arg("-NoProfile");
    command
}

struct Temp(PathBuf);

#[test]
fn current_version_has_a_changelog_entry() {
    let heading = concat!("## [", env!("CARGO_PKG_VERSION"), "]");
    assert!(
        include_str!("../CHANGELOG.md")
            .lines()
            .any(|line| line.starts_with(heading))
    );
}

impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "bob-{name}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

#[test]
fn file_operations() {
    let root = Temp::new("files");
    let folder = root.0.join("Z");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("data");
    fs::write(&source, "keep").unwrap();
    for bad in ["", "..", ".", "foo/bar", "../x", "a/"] {
        assert!(destination(&folder, bad).is_err())
    }
    let target = destination(&root.0, "backup").unwrap();
    copy(&folder, &target).unwrap();
    assert_eq!(fs::read(target.join("data")).unwrap(), b"keep");
    assert!(copy(&folder, &folder.join("loop")).is_err());
    let file = root.0.join("A");
    fs::write(&file, "old").unwrap();
    assert!(copy(&source, &file).is_err());
    assert!(renamore::rename_exclusive(&source, &file).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"old");
    renamore::rename_exclusive(&source, folder.join("new")).unwrap();
    let rows = scan(&root.0).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["backup", "Z", "A"]
    );
    assert_eq!(rows[2].bytes, Some(3));
}

#[test]
fn nested_repo() {
    let root = Temp::new("git");
    let sub = root.0.join("sub folder");
    fs::create_dir_all(sub.join("child")).unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&root.0)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    git(&["init", "-q", "-b", "example"]);
    fs::write(sub.join("child/a"), "old").unwrap();
    assert_eq!(
        status(&sub.join("child")).unwrap().changes["a"],
        "Untracked"
    );
    git(&["add", "."]);
    fs::write(sub.join("child/a"), "changed").unwrap();
    fs::write(sub.join("loose file"), "").unwrap();
    let repo = status(&sub).unwrap();
    assert_eq!(repo.root.as_ref(), Some(&root.0));
    assert!(repo.branch.contains("example"));
    assert_eq!(repo.changes["child"], "Partial");
    assert_eq!(repo.changes["loose file"], "Untracked");
    fs::write(sub.join(".hidden"), "").unwrap();
    let rows = scan(&sub).unwrap();
    assert_eq!(matching(&rows, "", false, None).count(), 2);
    assert_eq!(matching(&rows, "", true, None).count(), 3);
    assert_eq!(matching(&rows, "file", true, Some(&repo)).count(), 1);
    assert_eq!(status(&sub.join("child")).unwrap().changes["a"], "Partial");
    git(&["add", "sub folder/child/a"]);
    assert_eq!(status(&sub).unwrap().changes["child"], "Staged");
    fs::write(sub.join("child/other"), "").unwrap();
    assert_eq!(status(&sub).unwrap().changes["child"], "Mixed");
    fs::remove_file(sub.join("child/a")).unwrap();
    let child = status(&sub.join("child")).unwrap();
    assert_eq!(child.deleted, 1);
    assert_eq!(child.changes["a"], "Deleted");
}

#[test]
fn sorting_keeps_folders_first() {
    use std::time::{Duration, UNIX_EPOCH};
    let root = Temp::new("sorting");
    fs::create_dir(root.0.join("zz")).unwrap();
    fs::write(root.0.join("a.TXT"), "10").unwrap();
    fs::write(root.0.join("b.rs"), "1234567890").unwrap();
    fs::write(root.0.join("c.txt"), "ab").unwrap();
    let mut rows = scan(&root.0).unwrap();
    for (row, seconds) in rows.iter_mut().zip([0, 3, 1, 2]) {
        row.modified = Some(UNIX_EPOCH + Duration::from_secs(seconds));
    }
    let mut repo = Repo::default();
    repo.changes.insert("b.rs".into(), "Modified".into());
    repo.changes.insert("a.TXT".into(), "Staged".into());
    let sorted = |column: Sort, descending| {
        let mut list = matching(&rows, "", false, None).collect::<Vec<_>>();
        column.order(&mut list, &rows, &repo, descending);
        list
    };
    assert_eq!(sorted(Sort::Name, true), [0, 3, 2, 1]);
    assert_eq!(sorted(Sort::Size, false), [0, 1, 3, 2]);
    assert_eq!(sorted(Sort::Size, true), [0, 2, 1, 3]);
    assert_eq!(sorted(Sort::Kind, false), [0, 2, 1, 3]);
    assert_eq!(sorted(Sort::Modified, true), [0, 1, 3, 2]);
    assert_eq!(sorted(Sort::Git, false), [0, 3, 2, 1]);
}

#[test]
#[ignore]
fn large_folder() {
    let root = Temp::new("speed");
    for i in 0..10000 {
        fs::File::create(root.0.join(format!("item-{i}"))).unwrap();
    }
    let start = std::time::Instant::now();
    let rows = scan(&root.0).unwrap();
    assert_eq!(rows.len(), 10000);
    eprintln!("10k scan and sort {:?}", start.elapsed());
    let start = std::time::Instant::now();
    assert_eq!(
        matching(&rows, "item-99", false, None)
            .collect::<Vec<_>>()
            .len(),
        111
    );
    eprintln!("filter {:?}", start.elapsed());
}

#[test]
fn zoom_stops_at_each_end() {
    use crate::views::Layout::{self, *};
    assert_eq!(Details.next(false), Details);
    assert_eq!(ExtraLarge.next(true), ExtraLarge);
    for pair in Layout::ALL.windows(2) {
        assert_eq!(pair[0].next(true), pair[1]);
        assert_eq!(pair[1].next(false), pair[0]);
    }
    assert_eq!(ExtraLarge.columns(100.), 1);
    assert_eq!(Medium.columns(930.), 8);
}

#[cfg(windows)]
#[test]
#[ignore = "opens a GPUI window"]
fn wheel_in_window() {
    use crate::{Browser, views::Layout};
    use gpui::{AppContext, Application, ScrollDelta, ScrollWheelEvent, point, px};
    let temp = Temp::new("wheel");
    let path = temp.0.clone();
    let passed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let finished = passed.clone();
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            cx.open_window(Default::default(), move |w, cx| {
                let browser = cx.new(|cx| {
                    Browser::new(w, cx, path.clone(), path, bob_fs_backend::default_backend())
                });
                let view = browser.clone();
                w.on_next_frame(move |w, cx| {
                    let mut event = ScrollWheelEvent {
                        delta: ScrollDelta::Lines(point(0., 3.)),
                        ..Default::default()
                    };
                    let mut send = |event: ScrollWheelEvent| {
                        view.update(cx, |this, cx| this.on_wheel(&event, w, cx));
                        view.read(cx).layout
                    };
                    let mut ok = send(event.clone()) == Layout::Details;
                    event.modifiers.control = true;
                    for layout in Layout::ALL.into_iter().skip(1) {
                        ok &= send(event.clone()) == layout;
                    }
                    event.delta = ScrollDelta::Pixels(point(px(0.), px(-12.)));
                    ok &= send(event.clone()) == Layout::ExtraLarge;
                    ok &= send(event) == Layout::Large;
                    finished.store(ok, std::sync::atomic::Ordering::Relaxed);
                    cx.quit();
                });
                cx.new(|cx| gpui_component::Root::new(browser, w, cx))
            })
            .unwrap();
        });
    assert!(passed.load(std::sync::atomic::Ordering::Relaxed));
}

#[cfg(windows)]
#[test]
#[ignore = "opens a GPUI window and streams a million generated entries"]
fn million_in_window() {
    struct Generated;
    impl bob_fs_backend::Backend for Generated {
        fn visit(
            &self,
            folder: &std::path::Path,
            emit: &mut dyn FnMut(bob_core::Entry) -> bool,
        ) -> std::io::Result<()> {
            for i in 0..1_000_000 {
                let name = format!("item-{i:06}.txt");
                if !emit(bob_core::Entry {
                    path: folder.join(&name),
                    key: name.clone(),
                    name,
                    dir: false,
                    hidden: false,
                    bytes: Some(0),
                    modified: None,
                }) {
                    break;
                }
            }
            Ok(())
        }
    }
    check_streaming_window(&Generated, Temp::new("million"));
}

#[cfg(windows)]
#[test]
#[ignore = "creates one million temporary files and opens a GPUI window"]
fn million_on_disk() {
    let temp = Temp::new("million-disk");
    let start = std::time::Instant::now();
    for i in 0..1_000_000 {
        let prefix = if i % 100 == 0 {
            "東京-🦀-café"
        } else {
            "item"
        };
        fs::File::create_new(temp.0.join(format!("{prefix}-{i:06}.txt"))).unwrap();
        if [1, 10, 100, 1000, 10000, 100000, 1000000].contains(&(i + 1))
            && let Some(probe) = std::env::var_os("BOB_RELEASE_PROBE")
        {
            for backend in ["std", "win32", "win32", "std"] {
                assert!(
                    std::process::Command::new(&probe)
                        .arg("sample")
                        .arg(&temp.0)
                        .arg((i + 1).to_string())
                        .arg(backend)
                        .status()
                        .unwrap()
                        .success()
                );
            }
        }
        if (i + 1) % 100_000 == 0 {
            eprintln!("created={} elapsed={:?}", i + 1, start.elapsed());
        }
    }
    let backend = bob_fs_backend::default_backend();
    let start = std::time::Instant::now();
    let mut count = 0;
    bob_model::stream(
        backend,
        &temp.0,
        |rows, done| {
            if count == 0 {
                eprintln!("first_batch={} elapsed={:?}", rows.len(), start.elapsed());
            }
            count = rows.len();
            if done {
                eprintln!("enumerated={count} elapsed={:?}", start.elapsed());
            }
            true
        },
        || false,
    )
    .unwrap();
    assert_eq!(count, 1_000_000);
    check_streaming_window(backend, temp);
}

#[cfg(windows)]
fn check_streaming_window(backend: &'static dyn bob_fs_backend::Backend, temp: Temp) {
    use crate::Browser;
    use gpui::{AppContext, Application};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };
    let path = temp.0.clone();
    let passed = Arc::new(AtomicBool::new(false));
    let result = passed.clone();
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            cx.open_window(Default::default(), move |w, cx| {
                let start = Instant::now();
                let view = cx.new(|cx| Browser::new(w, cx, path.clone(), path, backend));
                let mut selected = None;
                w.observe(&view, cx, move |view, w, cx| {
                    let browser = view.read(cx);
                    if selected.is_none() && browser.loading && !browser.visible.is_empty() {
                        let count = browser.visible.len();
                        let first = start.elapsed();
                        selected = view.update(cx, |this, cx| {
                            this.command("down", w, cx);
                            this.current().map(|entry| entry.path.clone())
                        });
                        eprintln!(
                            "first={first:?} visible={count} selected_at={:?}",
                            start.elapsed()
                        );
                    } else if !browser.loading && browser.visible.len() == 1_000_000 {
                        let current = browser.current().map(|entry| entry.path.clone());
                        result.store(selected.is_some() && selected == current, Ordering::Release);
                        eprintln!("all_visible={:?}", start.elapsed());
                        cx.quit();
                    }
                })
                .detach();
                cx.spawn(async move |cx| {
                    gpui::Timer::after(Duration::from_secs(180)).await;
                    _ = cx.update(|cx| cx.quit());
                })
                .detach();
                cx.new(|cx| gpui_component::Root::new(view, w, cx))
            })
            .unwrap();
        });
    assert!(passed.load(Ordering::Acquire));
}

#[cfg(windows)]
#[test]
fn reserved_destinations() {
    let root = Temp::new("reserved");
    for name in [
        "CON.txt", "aux", "com1", "Lpt9.log", "note.", "note ", "x:y", "a?",
    ] {
        assert!(destination(&root.0, name).is_err(), "{name}");
    }
}
#[test]
fn incomplete_directory_is_never_published() {
    let root = Temp::new("partial");
    let src = root.0.join("source");
    fs::create_dir(&src).unwrap();
    let dest = root.0.join("dest");
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing", src.join("link")).unwrap();
    #[cfg(windows)]
    let _lock = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(src.join("locked"))
            .unwrap()
    };
    assert!(copy(&src, &dest).is_err());
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn interrupted_transfers_leave_no_output() {
    use std::io::ErrorKind;
    let root = Temp::new("faults");
    let source = root.0.join("original");
    let target = root.0.join("new");
    let bytes = vec![42u8; 4 * 1024 * 1024];
    fs::write(&source, &bytes).unwrap();
    for error in [
        ErrorKind::StorageFull,
        ErrorKind::Interrupted,
        ErrorKind::PermissionDenied,
    ] {
        let result = bob_jobs::copy_with(&source, &target, &mut |done, _| {
            if done > 0 { Err(error.into()) } else { Ok(()) }
        });
        assert_eq!(result.unwrap_err().kind(), error);
        assert_eq!(fs::read(&source).unwrap(), bytes);
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    }
}

#[test]
fn replace_round_trip_and_collision() {
    use bob_jobs::{Conflict, transfer};
    let root = Temp::new("history");
    let src = root.0.join("source");
    let dest = root.0.join("dest");
    fs::write(&src, "new").unwrap();
    fs::write(&dest, "old").unwrap();
    let mut op = transfer(&src, &dest, false, Conflict::Replace, &mut |_, _| Ok(())).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"new");
    op.undo().unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    op.redo().unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"new");
    let moved = root.0.join("moved");
    let mut mv = transfer(&src, &moved, true, Conflict::Stop, &mut |_, _| Ok(())).unwrap();
    fs::write(&src, "other").unwrap();
    assert!(mv.undo().is_err());
    assert_eq!(fs::read(&src).unwrap(), b"other");
    assert_eq!(fs::read(&moved).unwrap(), b"new");
}
#[test]
fn failed_replace_restores_original() {
    let root = Temp::new("rollback");
    let src = root.0.join("a");
    let dest = root.0.join("b");
    fs::write(&src, "new").unwrap();
    fs::write(&dest, "keep").unwrap();
    assert!(
        bob_jobs::transfer(
            &src,
            &dest,
            false,
            bob_jobs::Conflict::Replace,
            &mut |_, _| Err(std::io::ErrorKind::Interrupted.into())
        )
        .is_err()
    );
    assert_eq!(fs::read(&dest).unwrap(), b"keep");
    assert_eq!(fs::read(&src).unwrap(), b"new");
}

#[cfg(windows)]
#[test]
fn windows_transfer_edges() {
    let root = Temp::new("edges");
    let source = root.0.join("data");
    fs::write(&source, "main").unwrap();
    fs::write(root.0.join("data:notes"), "extra").unwrap();
    let other = root.0.join("OTHER");
    fs::write(&other, "keep").unwrap();
    assert!(copy(&source, &root.0.join("other")).is_err());
    assert_eq!(fs::read(&other).unwrap(), b"keep");
    let deep = (0..32).fold(root.0.clone(), |p, i| p.join(format!("directory-{i}")));
    fs::create_dir_all(&deep).unwrap();
    let dest = deep.join("backup");
    copy(&source, &dest).unwrap();
    assert_eq!(fs::read(deep.join("backup:notes")).unwrap(), b"extra");
    assert_eq!(
        fs::metadata(&source).unwrap().modified().unwrap(),
        fs::metadata(&dest).unwrap().modified().unwrap()
    );
    let junction = root.0.join("real/junction");
    let dir = root.0.join("real");
    fs::create_dir(&dir).unwrap();
    assert!(powershell().args(["-Command","New-Item -ItemType Junction -Path real/junction -Target (Resolve-Path real).Path -ErrorAction Stop | Out-Null"]).current_dir(&root.0).status().unwrap().success());
    assert!(copy(&junction, &root.0.join("bad")).is_err());
    assert!(copy(&dir, &root.0.join("loop")).is_err());
    assert!(dir.exists());
}

#[test]
fn redo_refuses_changed_destination() {
    let root = Temp::new("redo");
    let src = root.0.join("source");
    let dest = root.0.join("dest");
    fs::write(&src, "new").unwrap();
    fs::write(&dest, "old").unwrap();
    let mut op = bob_jobs::transfer(
        &src,
        &dest,
        false,
        bob_jobs::Conflict::Replace,
        &mut |_, _| Ok(()),
    )
    .unwrap();
    op.undo().unwrap();
    fs::write(&dest, "different").unwrap();
    assert!(op.redo().is_err());
    assert_eq!(fs::read(dest).unwrap(), b"different");
}

#[cfg(windows)]
#[test]
fn protected_folder_metadata() {
    let temp = Temp::new("metadata");
    let src = temp.0.join("source");
    let dest = temp.0.join("backup");
    fs::create_dir(&src).unwrap();
    let ps = |script: &str| {
        let out = powershell()
            .args(["-Command", script])
            .current_dir(&temp.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    ps(
        "$ErrorActionPreference='Stop'; $acl=(Get-Item source).GetAccessControl(); $acl.SetAccessRuleProtection($true,$true); (Get-Item source).SetAccessControl($acl); (Get-Item source).LastWriteTimeUtc=[datetime]'2001-01-01'",
    );
    copy(&src, &dest).unwrap();
    assert_eq!(
        fs::metadata(&src).unwrap().modified().unwrap(),
        fs::metadata(&dest).unwrap().modified().unwrap()
    );
    ps(
        "if(!(Get-Item source).GetAccessControl().AreAccessRulesProtected){throw 'source unprotected'}; if(!(Get-Item backup).GetAccessControl().AreAccessRulesProtected){throw 'backup unprotected'}",
    );
}

#[test]
fn changed_child_blocks_source_recycling() {
    let temp = Temp::new("verify");
    let source = temp.0.join("source");
    let target = temp.0.join("target");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("child"), b"old").unwrap();
    let op = bob_jobs::transfer(
        &source,
        &target,
        false,
        bob_jobs::Conflict::Stop,
        &mut |_, _| Ok(()),
    )
    .unwrap();
    op.verify_copy(&source, &mut || Ok(())).unwrap();
    fs::write(source.join("child"), b"new").unwrap();
    assert!(op.verify_copy(&source, &mut || Ok(())).is_err());
    assert_eq!(fs::read(target.join("child")).unwrap(), b"old");
}

#[test]
fn disappearing_source_and_recursive_destination() {
    let root = Temp::new("vanish");
    let src = root.0.join("source");
    fs::create_dir(&src).unwrap();
    let file = src.join("data");
    fs::write(&file, b"contents").unwrap();
    assert!(copy(&src, &src.join("nested")).is_err());
    let dest = root.0.join("dest");
    let mut calls = 0;
    assert!(
        bob_jobs::copy_with(&src, &dest, &mut |_, _| {
            calls += 1;
            if calls == 2 {
                fs::remove_file(&file)?
            }
            Ok(())
        })
        .is_err()
    );
    assert_eq!(calls, 2);
    assert!(!dest.exists());
    assert_eq!(root.0.read_dir().unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn retry_locked_file_after_skipping_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = Temp::new("retry");
    let src = root.0.join("source");
    let dest = root.0.join("dest");
    fs::write(&src, b"locked").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&src)
        .unwrap();
    assert!(copy(&src, &dest).is_err());
    assert!(!dest.exists());
    let other = root.0.join("other");
    fs::write(&other, b"ok").unwrap();
    copy(&other, &root.0.join("next")).unwrap();
    drop(lock);
    copy(&src, &dest).unwrap();
    assert_eq!(fs::read(dest).unwrap(), b"locked");
}

#[cfg(unix)]
#[test]
fn refuses_symlink_loop() {
    let root = Temp::new("loop");
    let src = root.0.join("source");
    fs::create_dir(&src).unwrap();
    std::os::unix::fs::symlink(&src, src.join("again")).unwrap();
    assert!(copy(&src, &root.0.join("dest")).is_err());
}

#[test]
fn parallel_tree_cancel_and_retry() {
    let root = Temp::new("parallel");
    let src = root.0.join("src");
    let dest = root.0.join("dest");
    fs::create_dir(&src).unwrap();
    for i in 0..32 {
        fs::write(src.join(i.to_string()), [i; 64]).unwrap()
    }
    let err = bob_jobs::copy_with(&src, &dest, &mut |done, _| {
        if done > 0 {
            Err(std::io::ErrorKind::Interrupted.into())
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    copy(&src, &dest).unwrap();
    for i in 0..32 {
        assert_eq!(fs::read(dest.join(i.to_string())).unwrap(), [i; 64])
    }
}
