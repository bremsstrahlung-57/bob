use bob_fs_backend::{Standard, scan_with};
use bob_model::matching;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> io::Result<Self> {
        let root = env::temp_dir().join(format!("bob-bench-{}", std::process::id()));
        fs::create_dir(&root)?;
        Ok(Self(root))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Cleanup failed for {}: {error}", self.0.display());
        }
    }
}

fn populate(root: &Path, count: usize) -> io::Result<PathBuf> {
    let folder = root.join(format!("flat-{count}"));
    fs::create_dir(&folder)?;
    for i in 0..count {
        let prefix = if i % 100 == 0 {
            "東京-🦀-café"
        } else {
            "item"
        };
        fs::File::create_new(folder.join(format!("{prefix}-{i:06}.txt")))?;
    }
    Ok(folder)
}

fn deep(root: &Path) -> io::Result<PathBuf> {
    let mut path = root.to_owned();
    for i in 0..32 {
        path.push(format!("directory-{i}"));
        fs::create_dir(&path)?;
    }
    fs::File::create_new(path.join("नमस्ते-🌿.txt"))?;
    Ok(path)
}

fn measure(path: &Path, count: usize) -> io::Result<()> {
    let start = Instant::now();
    let rows = scan_with(&Standard, path)?;
    let scan_time = start.elapsed();
    assert_eq!(rows.len(), count);
    #[cfg(windows)]
    if count <= 100_000 {
        use bob_fs_backend::{Backend, Win32};
        for (label, backend) in [
            ("Win32", &Win32 as &dyn Backend),
            ("std", &Standard),
            ("std", &Standard),
            ("Win32", &Win32),
        ] {
            let start = Instant::now();
            let other = scan_with(backend, path)?;
            let elapsed = start.elapsed();
            assert_eq!(rows.len(), other.len());
            for (a, b) in rows.iter().zip(&other) {
                assert_eq!(a, b);
            }
            println!("count={count} backend={label} scan_sort={elapsed:?}");
        }
    }
    let start = Instant::now();
    let hits = matching(&rows, "東京", true, None).collect::<Vec<_>>();
    let filter_time = start.elapsed();
    let storage = rows.capacity() * size_of::<bob_core::Entry>()
        + rows
            .iter()
            .map(|row| row.path.capacity() + row.name.capacity() + row.key.capacity())
            .sum::<usize>();
    if count == 1 {
        assert_eq!(rows[0].name, "नमस्ते-🌿.txt");
    } else {
        assert_eq!(hits.len(), count.div_ceil(100));
    }
    println!(
        "count={count} scan_sort={scan_time:?} filter={filter_time:?} matches={} row_capacity_bytes_per_entry={}",
        hits.len(),
        storage.div_ceil(count)
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let trace = bob_core::trace::start();
    let mut args = env::args_os().skip(1);
    let sizes = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        None | Some("all") => &[10_000, 100_000, 1_000_000][..],
        Some("10k") => &[10_000][..],
        Some("100k") => &[100_000][..],
        Some("1m") => &[1_000_000][..],
        _ => return Err(io::Error::other("Expected all, 10k, 100k or 1m")),
    };
    let probe = args.next();
    let probe_args = args.collect::<Vec<_>>();
    let root = Fixture::new()?;
    let leaf = deep(&root.0)?;
    println!(
        "deep path UTF-16 units={}",
        leaf.to_string_lossy().encode_utf16().count()
    );
    measure(&leaf, 1)?;
    for &count in sizes {
        println!("Creating {count} entries");
        let folder = populate(&root.0, count)?;
        measure(&folder, count)?;
        if let Some(program) = &probe
            && !Command::new(program)
                .args(&probe_args)
                .arg(&folder)
                .status()?
                .success()
        {
            return Err(io::Error::other("Desktop benchmark failed"));
        }
    }
    if let Some(trace) = trace {
        trace.write(io::stderr().lock())?;
    }
    Ok(())
}

#[test]
fn fixture_round_trip() -> io::Result<()> {
    use bob_fs_backend::{Backend, Mock, scan};
    let root = Fixture::new()?;
    let leaf = deep(&root.0)?;
    assert!(leaf.to_string_lossy().encode_utf16().count() > 260);
    measure(&leaf, 1)?;
    let folder = populate(&root.0, 101)?;
    fs::create_dir(folder.join(".hidden"))?;
    measure(&folder, 102)?;
    let mock = Mock(scan(&folder)?);
    let backends: &[&dyn Backend] = &[
        &mock,
        &Standard,
        #[cfg(windows)]
        &bob_fs_backend::Win32,
    ];
    for backend in backends {
        let mut seen = 0;
        backend.visit(&folder, &mut |_| {
            seen += 1;
            false
        })?;
        assert_eq!(seen, 1);
    }
    let path = root.0.clone();
    drop(root);
    assert!(!path.try_exists()?);
    Ok(())
}
