use super::*;
use std::{
    cell::Cell,
    ffi::OsString,
    mem::{MaybeUninit, offset_of},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    time::{Duration, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, HANDLE},
    Storage::FileSystem::*,
};

thread_local! {
    static BUFFER: Cell<Vec<MaybeUninit<u64>>> = const { Cell::new(Vec::new()) };
}

pub struct Win32;

pub struct Drive {
    pub root: std::path::PathBuf,
    pub name: String,
    pub space: Option<(u64, u64)>,
}

pub fn drives() -> Vec<Drive> {
    use windows::core::HSTRING;
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, letter)| {
            let path = format!("{letter}:\\");
            let root = HSTRING::from(&path);
            let kind = unsafe { GetDriveTypeW(&root) };
            let fallback = match kind {
                2 => "Removable",
                3 => "Local Disk",
                4 => "Network",
                5 => "Optical",
                _ => "Drive",
            };
            let mut label = [0u16; 261];
            let (mut free, mut total) = (0, 0);
            // Avoid waking disconnected network shares and empty optical drives.
            let space = if matches!(kind, 2 | 3 | 6) {
                unsafe {
                    let result =
                        GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None);
                    if result.is_ok() && total > 0 {
                        _ = GetVolumeInformationW(&root, Some(&mut label), None, None, None, None);
                        Some((free.min(total), total))
                    } else {
                        None
                    }
                }
            } else {
                None
            };
            let len = label.iter().position(|&c| c == 0).unwrap_or(label.len());
            let volume = String::from_utf16_lossy(&label[..len]);
            let title = if volume.is_empty() { fallback } else { &volume };
            Drive {
                root: path.into(),
                name: format!("{title} ({letter}:)"),
                space,
            }
        })
        .collect()
}
impl Backend for Win32 {
    fn visit(&self, folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()> {
        if let Some(result) = small_directory(folder, emit) {
            return result;
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(folder)
        else {
            return Standard.visit(folder, emit);
        };
        let mut buffer = BUFFER.take();
        let result = enumerate(&file, folder, emit, &mut buffer);
        BUFFER.set(buffer);
        result
    }
}

fn enumerate(
    file: &std::fs::File,
    folder: &Path,
    emit: &mut dyn FnMut(Entry) -> bool,
    buffer: &mut Vec<MaybeUninit<u64>>,
) -> io::Result<()> {
    let mut size = 4096;
    let mut first = true;
    loop {
        buffer.resize(size / 8, MaybeUninit::uninit());
        // The synchronous call initializes only the linked records. u64 provides their alignment.
        if let Err(error) = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileFullDirectoryInfo,
                buffer.as_mut_ptr().cast(),
                size as u32,
            )
        } {
            if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                return Ok(());
            }
            if first {
                return Standard.visit(folder, emit);
            }
            return Err(error.into());
        }
        first = false;
        let mut offset = 0;
        loop {
            // Read only the fixed fields and counted UTF-16 units, never the trailing padding.
            let ptr = unsafe {
                buffer
                    .as_ptr()
                    .byte_add(offset)
                    .cast::<FILE_FULL_DIR_INFO>()
            };
            let data = unsafe { &*ptr };
            let length = data.FileNameLength as usize;
            let start = offset + offset_of!(FILE_FULL_DIR_INFO, FileName);
            if length % 2 != 0 || start + length > size {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let units = unsafe {
                std::slice::from_raw_parts(
                    buffer.as_ptr().byte_add(start).cast::<u16>(),
                    length / 2,
                )
            };
            if units != [46] && units != [46, 46] {
                if !emit(entry(
                    folder,
                    units,
                    data.FileAttributes,
                    data.LastWriteTime as u64,
                    data.EndOfFile as u64,
                )) {
                    return Ok(());
                }
            }
            let next = data.NextEntryOffset as usize;
            if next == 0 {
                break;
            }
            offset += next;
            if offset % 8 != 0 || offset + size_of::<FILE_FULL_DIR_INFO>() > size {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        size = (size * 2).min(65536);
    }
}
fn entry(folder: &Path, units: &[u16], attributes: u32, ticks: u64, size: u64) -> Entry {
    let (name, path) = match String::from_utf16(units) {
        Ok(name) => {
            let path = folder.join(&name);
            (name, path)
        }
        Err(_) => {
            let raw = OsString::from_wide(units);
            (raw.to_string_lossy().into_owned(), folder.join(raw))
        }
    };

    let dir = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;

    Entry {
        key: name.to_lowercase(),
        hidden: name.starts_with('.') || attributes & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        name,
        dir: if link { path.is_dir() } else { dir },
        path,
        bytes: (!dir && !link).then_some(size),
        modified: (UNIX_EPOCH - Duration::from_secs(11_644_473_600)).checked_add(Duration::new(
            ticks / 10_000_000,
            (ticks % 10_000_000) as u32 * 100,
        )),
    }
}

fn small_directory(folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> Option<io::Result<()>> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    if !folder.is_absolute() {
        return None;
    }
    let mut pattern = [0u16; 248];
    let mut end = 0;
    for unit in folder.as_os_str().encode_wide() {
        if end == 245 || unit == 0 {
            return None;
        }
        pattern[end] = unit;
        end += 1;
    }
    if !matches!(pattern[end - 1], 47 | 92) {
        pattern[end] = 92;
        end += 1;
    }
    pattern[end] = 42;
    let mut data = WIN32_FIND_DATAW::default();
    // FindFirst includes the first record in the open. Keep the prefix private until EOF.
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
    }
    .ok()?;
    let mut rows = Vec::new();
    let finished = loop {
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let units = &data.cFileName[..len];
        if units != [46] && units != [46, 46] {
            if rows.len() == 128 {
                break false;
            }
            let time = data.ftLastWriteTime;
            let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
            let size = (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow);
            rows.push(entry(folder, units, data.dwFileAttributes, ticks, size));
        }
        if let Err(error) = unsafe { FindNextFileW(handle, &mut data) } {
            break error.code() == ERROR_NO_MORE_FILES.to_hresult();
        }
    };
    unsafe {
        let _ = FindClose(handle);
    }
    if !finished {
        return None;
    }
    for row in rows {
        if !emit(row) {
            break;
        }
    }
    Some(Ok(()))
}
