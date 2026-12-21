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
    {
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
    if count == 1 && !path.ends_with("flat-1") {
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

fn sample(
    path: &Path,
    count: usize,
    label: &str,
    backend: &dyn bob_fs_backend::Backend,
) -> io::Result<()> {
    struct Input(std::sync::Mutex<Vec<bob_core::Entry>>);
    impl bob_fs_backend::Backend for Input {
        fn visit(&self, _: &Path, emit: &mut dyn FnMut(bob_core::Entry) -> bool) -> io::Result<()> {
            for row in self.0.lock().unwrap().drain(..) {
                if !emit(row) {
                    break;
                }
            }
            Ok(())
        }
    }
    let start = Instant::now();
    let mut raw = Vec::new();
    backend.visit(path, &mut |row| {
        raw.push(row);
        true
    })?;
    let enumerate = start.elapsed();
    assert_eq!(raw.len(), count);
    let before = raw.capacity() * size_of::<bob_core::Entry>()
        + raw
            .iter()
            .map(|r| r.name.capacity() + r.path.capacity() + r.key.capacity())
            .sum::<usize>();
    let mut rows = bob_model::Rows::default();
    let alloc = Instant::now();
    bob_model::stream(
        &Input(std::sync::Mutex::new(raw)),
        path,
        |snapshot, done| {
            if done {
                rows = snapshot
            }
            true
        },
        || false,
    )?;
    let allocate = alloc.elapsed();
    let repo = Default::default();
    let sort = Instant::now();
    let (ids, positions) = rows.order(&repo, "", true, false, bob_model::Sort::Name, false);
    let sorted = sort.elapsed();
    let retained = rows.storage() + (ids.capacity() + positions.capacity()) * size_of::<usize>();
    let filter = Instant::now();
    let hits = rows.filter(&repo, "東京", true, false, || false).unwrap();
    let filtered = filter.elapsed();
    assert_eq!(hits.len(), count.div_ceil(100));
    let mut reference = scan_with(&Standard, path)?;
    reference.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    for (id, expected) in ids.into_iter().zip(reference) {
        assert_eq!(rows.entry(id), expected)
    }
    println!(
        "backend={label} count={count} enumerate_ns={} allocate_ns={} sort_ns={} total_ns={} filter_ns={} before_B={} packed_B={} with_indexes_B={}",
        enumerate.as_nanos(),
        allocate.as_nanos(),
        sorted.as_nanos(),
        (enumerate + allocate + sorted).as_nanos(),
        filtered.as_nanos(),
        before.div_ceil(count),
        rows.storage().div_ceil(count),
        retained.div_ceil(count)
    );
    Ok(())
}
fn main() -> io::Result<()> {
    let trace = bob_core::trace::start();
    let mut args = env::args_os().skip(1);
    let sizes = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("sample") => {
            let path = PathBuf::from(args.next().expect("fixture"));
            let count = args.next().unwrap().to_str().unwrap().parse().unwrap();
            let label = args.next().unwrap();
            let backend: &dyn bob_fs_backend::Backend = match label.to_str().unwrap() {
                "std" => &Standard,
                #[cfg(windows)]
                "win32" => &bob_fs_backend::Win32,
                _ => return Err(io::Error::other("Unknown backend")),
            };
            return sample(&path, count, label.to_str().unwrap(), backend);
        }
        Some("prepare") => {
            let path = PathBuf::from(args.next().expect("new fixture root"));
            let limit = args.next().map_or(1_000_000, |arg| {
                arg.to_str().unwrap().parse().expect("maximum folder size")
            });
            fs::create_dir(&path)?;
            for count in [1, 10, 100, 1000, 10000, 100000, 1000000] {
                if count > limit {
                    break;
                }
                populate(&path, count)?;
            }
            return Ok(());
        }
        None | Some("all") => &[1, 10, 100, 1000, 10_000, 100_000, 1_000_000][..],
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
