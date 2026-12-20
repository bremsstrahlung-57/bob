use std::{
    io,
    path::Path,
    sync::{Condvar, Mutex},
    time::Duration,
};

#[cfg(unix)]
fn device(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(path.metadata().ok()?.dev())
}

#[cfg(windows)]
fn device(path: &Path) -> Option<u64> {
    use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows::{
        Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::*,
            System::{IO::DeviceIoControl, Ioctl::VOLUME_DISK_EXTENTS},
        },
        core::{HSTRING, PCWSTR},
    };
    let mut mount = [0; 1024];
    let mut volume = [0; 128];
    // Both buffers remain alive through the synchronous volume lookups.
    unsafe {
        GetVolumePathNameW(&HSTRING::from(path.as_os_str()), &mut mount).ok()?;
        GetVolumeNameForVolumeMountPointW(PCWSTR(mount.as_ptr()), &mut volume).ok()?;
    }
    let end = volume.iter().position(|&c| c == 0)?.checked_sub(1)?;
    let name = std::ffi::OsString::from_wide(&volume[..end]);
    let file = std::fs::OpenOptions::new().access_mode(0).open(name).ok()?;
    let mut info = VOLUME_DISK_EXTENTS::default();
    let mut returned = 0;
    // Multiple extents or inaccessible devices use the exclusive fallback.
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            None,
            0,
            Some((&raw mut info).cast()),
            size_of_val(&info) as u32,
            Some(&mut returned),
            None,
        )
        .ok()?;
    }
    (info.NumberOfDiskExtents == 1).then_some(info.Extents[0].DiskNumber.into())
}

#[derive(Default)]
struct Active {
    exclusive: bool,
    disks: Vec<u64>,
}
impl Active {
    fn available(&self, wanted: &Option<Vec<u64>>) -> bool {
        !self.exclusive
            && match wanted {
                None => self.disks.is_empty(),
                Some(ids) => ids.iter().all(|id| !self.disks.contains(id)),
            }
    }
}
static ACTIVE: Mutex<Active> = Mutex::new(Active {
    exclusive: false,
    disks: Vec::new(),
});
static RELEASED: Condvar = Condvar::new();

pub struct Reservation(Option<Vec<u64>>);
impl Drop for Reservation {
    fn drop(&mut self) {
        let mut active = ACTIVE.lock().unwrap();
        if let Some(ids) = &self.0 {
            active.disks.retain(|id| !ids.contains(id))
        } else {
            active.exclusive = false
        }
        RELEASED.notify_all()
    }
}
pub fn reserve<'a>(
    paths: impl Iterator<Item = &'a Path>,
    mut check: impl FnMut() -> io::Result<()>,
) -> io::Result<Reservation> {
    let mut roots = std::collections::HashSet::new();
    let mut ids: Option<Vec<u64>> = Some(Vec::new());
    for path in paths {
        check()?;
        let root = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        if roots.insert(root) {
            let Some(id) = device(root) else {
                ids = None;
                break;
            };
            let list = ids.as_mut().unwrap();
            if !list.contains(&id) {
                list.push(id)
            }
        }
    }
    let mut active = ACTIVE.lock().unwrap();
    while !active.available(&ids) {
        drop(
            RELEASED
                .wait_timeout(active, Duration::from_millis(100))
                .unwrap(),
        );
        check()?;
        active = ACTIVE.lock().unwrap();
    }
    match &ids {
        Some(devices) => active.disks.extend(devices),
        None => active.exclusive = true,
    }
    Ok(Reservation(ids))
}

#[test]
fn overlapping_devices_wait() {
    let active = Active {
        exclusive: false,
        disks: vec![1, 3],
    };
    assert!(!active.available(&Some(vec![2, 3])));
    assert!(!active.available(&None));
    assert!(active.available(&Some(vec![2, 4])));
}
