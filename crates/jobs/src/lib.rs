#[cfg(windows)]
mod clone;
pub mod device;
mod history;
mod recovery;
pub use recovery::recover;
#[cfg(windows)]
pub mod bin;
mod recycle;
pub use history::{Conflict, Operation, transfer};
pub use recycle::{Recycled, recycle};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub fn destination(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            !suffix.is_empty() && "123456789¹²³".chars().any(|c| suffix == c.to_string())
        });
    if name.is_empty()
        || Path::new(name).file_name() != Some(name.as_ref())
        || name.contains('\0')
        || cfg!(windows)
            && (device
                || name.ends_with(['.', ' '])
                || name.contains([':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(|c| c.is_ascii_control()))
    {
        return Err(io::Error::other("Enter a valid single file or folder name"));
    }
    Ok(parent.join(name))
}

pub fn copy(source: &Path, target: &Path) -> io::Result<()> {
    copy_with(source, target, &mut |_, _| Ok(()))
}

type Progress<'a> = dyn FnMut(u64, u64) -> io::Result<()> + 'a;

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        // fixed: MoveFileExW needs extended paths. Resolve only parents so links stay links.
        let extended = |path: &Path| -> io::Result<PathBuf> {
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::other("Missing file name"))?;
            Ok(path.parent().unwrap().canonicalize()?.join(name))
        };
        renamore::rename_exclusive(extended(from)?, extended(to)?)
    }
    #[cfg(not(windows))]
    renamore::rename_exclusive(from, to)
}

pub fn copy_with(source: &Path, target: &Path, progress: &mut Progress<'_>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("Missing destination folder"))?
        .canonicalize()?;
    if parent.starts_with(source.canonicalize()?) {
        return Err(io::Error::other("Choose a destination outside the source"));
    }
    if target.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let stage = parent.join(format!(
        ".bob-copy-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&stage)?;
    let payload = stage.join("payload");
    // fixed: only publish a complete tree and never overwrite a racing destination.
    let result = copy_item(source, &payload, progress).and_then(|_| rename(&payload, target));
    let cleanup = if result.is_ok() {
        fs::remove_dir(&stage)
    } else {
        fs::remove_dir_all(&stage)
    };
    if let Err(error) = cleanup {
        let status = match result {
            Ok(()) => "Copy completed".into(),
            Err(e) => e.to_string(),
        };
        return Err(io::Error::other(format!(
            "{status}. Cleanup failed at {}: {error}",
            stage.display()
        )));
    }
    result
}

fn copy_small(files: &[(PathBuf, PathBuf)], progress: &mut Progress<'_>) -> io::Result<()> {
    if files.len() < 4 {
        for (source, target) in files {
            copy_item(source, target, progress)?
        }
        return Ok(());
    }
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (send, recv) = std::sync::mpsc::channel();
        for chunk in files.chunks(files.len().div_ceil(4)) {
            let send = send.clone();
            let stop = &cancelled;
            scope.spawn(move || {
                for (source, target) in chunk {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut size = 0;
                    let result = copy_item(source, target, &mut |_, total| {
                        size = total;
                        if stop.load(Ordering::Relaxed) {
                            return Err(io::ErrorKind::Interrupted.into());
                        }
                        Ok(())
                    });
                    let failed = result.is_err();
                    if send.send(result.map(|_| size)).is_err() || failed {
                        break;
                    }
                }
            });
        }
        drop(send);
        for result in recv {
            if let Err(error) = result.and_then(|n| progress(n, n)) {
                cancelled.store(true, Ordering::Relaxed);
                return Err(error);
            }
        }
        Ok(())
    })
}

fn copy_item(source: &Path, target: &Path, progress: &mut Progress<'_>) -> io::Result<()> {
    let info = source.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other(format!(
                "Cannot copy a reparse point: {}",
                source.display()
            )));
        }
    }
    progress(0, info.len())?;
    if info.is_dir() {
        fs::create_dir(target)?;
        let mut small = Vec::new();
        for child in fs::read_dir(source)? {
            let child = child?;
            let path = child.path();
            let dest = target.join(child.file_name());
            let meta = child.metadata()?;
            if meta.is_file() && meta.len() <= 1024 * 1024 {
                small.push((path, dest));
                if small.len() == 512 {
                    copy_small(&small, progress)?;
                    small.clear()
                }
            } else {
                copy_item(&path, &dest, progress)?
            }
        }
        copy_small(&small, progress)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
            use windows::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
            };
            let dir = fs::OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES.0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
                .open(target)?;
            dir.set_times(
                fs::FileTimes::new()
                    .set_created(info.created()?)
                    .set_modified(info.modified()?)
                    .set_accessed(info.accessed()?),
            )?;
        }
        #[cfg(unix)]
        fs::File::open(target)?.set_modified(info.modified()?)?;
        fs::set_permissions(target, info.permissions())?;
    } else if info.is_file() {
        copy_file(source, target, &info, progress)?;
    } else {
        return Err(io::Error::other(format!(
            "Cannot copy link or special file {}",
            source.display()
        )));
    }
    #[cfg(windows)]
    copy_access(source, target)?;
    Ok(())
}

#[cfg(windows)]
fn copy_access(source: &Path, target: &Path) -> io::Result<()> {
    use windows::{Win32::Security::*, core::HSTRING};
    let source = HSTRING::from(source.canonicalize()?.as_os_str());
    let target = HSTRING::from(target.as_os_str());
    let mut needed = 0;
    unsafe {
        // Read the self-relative descriptor into an aligned buffer before publishing.
        let _ = GetFileSecurityW(&source, DACL_SECURITY_INFORMATION.0, None, 0, &mut needed);
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
        let descriptor = PSECURITY_DESCRIPTOR(bytes.as_mut_ptr().cast());
        GetFileSecurityW(
            &source,
            DACL_SECURITY_INFORMATION.0,
            Some(descriptor),
            needed,
            &mut needed,
        )
        .ok()?;
        let mut control = 0;
        let mut revision = 0;
        GetSecurityDescriptorControl(descriptor, &mut control, &mut revision)?;
        let mut flags = DACL_SECURITY_INFORMATION;
        if control & SE_DACL_PROTECTED.0 != 0 {
            flags |= PROTECTED_DACL_SECURITY_INFORMATION;
        }
        SetFileSecurityW(&target, flags, descriptor).ok()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn copy_file(
    source: &Path,
    target: &Path,
    info: &fs::Metadata,
    progress: &mut Progress<'_>,
) -> io::Result<()> {
    use io::{Read, Write};
    let mut input = fs::File::open(source)?;
    let mut output = fs::File::create_new(target)?;
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0;
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        done += n as u64;
        progress(done, info.len())?;
    }
    output.set_modified(info.modified()?)?;
    output.set_permissions(info.permissions())?;
    output.sync_all()
}

#[cfg(windows)]
fn copy_file(
    source: &Path,
    target: &Path,
    info: &fs::Metadata,
    progress: &mut Progress<'_>,
) -> io::Result<()> {
    use windows::{
        Win32::{Foundation::HANDLE, Storage::FileSystem::*},
        core::HSTRING,
    };
    struct State<'a, 'b> {
        callback: &'a mut Progress<'b>,
        error: Option<io::Error>,
    }
    unsafe extern "system" fn report(
        total: i64,
        done: i64,
        _: i64,
        _: i64,
        _: u32,
        _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _: HANDLE,
        _: HANDLE,
        data: *const std::ffi::c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        // CopyFileExW invokes the callback synchronously while state is borrowed.
        let state = unsafe { &mut *data.cast_mut().cast::<State>() };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (state.callback)(done as u64, total as u64)
        }))
        .unwrap_or_else(|_| Err(io::Error::other("Progress callback failed")));
        match result {
            Ok(()) => PROGRESS_CONTINUE,
            Err(e) => {
                state.error = Some(e);
                PROGRESS_CANCEL
            }
        }
    }
    if clone::try_clone(source, target, info, progress)? {
        return Ok(());
    }
    let mut state = State {
        callback: progress,
        error: None,
    };
    let result = unsafe {
        CopyFileExW(
            &HSTRING::from(source.canonicalize()?.as_os_str()),
            &HSTRING::from(target.as_os_str()),
            Some(report),
            Some((&raw mut state).cast()),
            None,
            COPY_FILE_FAIL_IF_EXISTS
                | if info.len() >= 128 * 1024 * 1024 {
                    COPY_FILE_NO_BUFFERING
                } else {
                    COPYFILE_FLAGS(0)
                },
        )
    };
    if let Some(error) = state.error {
        return Err(error);
    }
    // fixed: CopyFileExW wraps Win32 sharing errors in an HRESULT.
    result.map_err(|error| {
        let code = error.code().0 as u32;
        if code >> 16 == 0x8007 {
            io::Error::from_raw_os_error((code & 0xffff) as i32)
        } else {
            error.into()
        }
    })
}
#[cfg(test)]
mod crash;
