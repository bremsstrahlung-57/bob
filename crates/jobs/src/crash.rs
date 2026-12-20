use super::*;

pub fn stop(point: u8) {
    if std::env::var("BOB_TEST_POINT")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        == Some(point)
    {
        std::process::exit(77)
    }
}

#[test]
#[ignore = "child process for restart test"]
fn child() {
    let root = PathBuf::from(std::env::var_os("BOB_TEST_ROOT").unwrap());
    let src = root.join("source");
    let dest = root.join("dest");
    recover().unwrap();
    assert_eq!(fs::read(&src).unwrap(), vec![7; 262144]);
    let bytes = fs::read(&dest).unwrap();
    assert!(bytes == b"old" || bytes == vec![7; 262144]);
    for entry in root.read_dir().unwrap() {
        let folder = entry.unwrap().path();
        if folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".bob-history-")
        {
            assert!(!folder.join("ready").exists());
            assert!(
                fs::read_to_string(folder.join("journal"))
                    .unwrap()
                    .ends_with("recovered destination present\n")
            );
            assert_eq!(folder.join("previous").exists(), bytes != b"old");
            fs::remove_dir_all(folder).unwrap();
        }
    }
    if std::env::var("BOB_TEST_POINT").unwrap() == "end" {
        return;
    }
    fs::write(&dest, b"old").unwrap();
    transfer(&src, &dest, false, Conflict::Replace, &mut |done, _| {
        if done > 0 {
            stop(1)
        }
        Ok(())
    })
    .unwrap();
    panic!("Missed interruption")
}

#[test]
#[ignore = "starts 1001 processes"]
fn restart() {
    let root = std::env::temp_dir().join(format!("bob-crash-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("source"), vec![7; 262144]).unwrap();
    fs::write(root.join("dest"), b"old").unwrap();
    let mut seed = 17u32;
    for i in 0..=1000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let point = if i == 1000 {
            "end".to_owned()
        } else {
            (seed % 5).to_string()
        };
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash::child", "--ignored", "--nocapture"])
            .env("LOCALAPPDATA", &root)
            .env("HOME", &root)
            .env("BOB_TEST_ROOT", &root)
            .env("BOB_TEST_POINT", point)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(if i == 1000 { 0 } else { 77 }),
            "iteration {i}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "requires a dedicated NTFS scratch volume"]
fn cross_volume() {
    let scratch = PathBuf::from(std::env::var_os("BOB_SCRATCH").unwrap());
    let root = std::env::temp_dir().join(format!("bob-cross-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("source");
    let dest = scratch.join("cross-volume-test");
    fs::write(&source, vec![42; 1_048_576]).unwrap();
    let result = transfer(&source, &dest, true, Conflict::Stop, &mut |_, _| Ok(()));
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::CrossesDevices);
    assert!(source.exists() && !dest.exists());
    let mut copy = transfer(&source, &dest, false, Conflict::Stop, &mut |_, _| Ok(())).unwrap();
    copy.verify_copy(&source, &mut || Ok(())).unwrap();
    assert_eq!(fs::read(&source).unwrap(), fs::read(&dest).unwrap());
    copy.undo().unwrap();
    assert!(!dest.exists() && source.exists());
    copy.redo().unwrap();
    copy.verify_copy(&source, &mut || Ok(())).unwrap();
    eprintln!("Verified cross-volume copy and history. Testing source recycling.");
    let mut deleted = recycle(&source).unwrap_or_else(|error| {
        let receipts = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|item| item.name == "source")
            .map(|item| item.original_parent)
            .collect::<Vec<_>>();
        panic!("Recycle failed for {source:?}, matching receipt locations {receipts:?}: {error}")
    });
    assert!(!source.exists() && dest.exists());
    deleted.undo().unwrap();
    assert_eq!(fs::read(&source).unwrap(), fs::read(&dest).unwrap());
}
