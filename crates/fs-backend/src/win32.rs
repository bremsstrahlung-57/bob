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
impl Backend for Win32 {
    fn visit(&self, folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()> {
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
                let raw = OsString::from_wide(units);
                let name = raw.to_string_lossy().into_owned();
                let path = folder.join(raw);
                let attributes = data.FileAttributes;
                let dir = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
                let ticks = data.LastWriteTime as u64;
                if !emit(Entry {
                    key: name.to_lowercase(),
                    hidden: name.starts_with('.') || attributes & FILE_ATTRIBUTE_HIDDEN.0 != 0,
                    name,
                    dir: if link { path.is_dir() } else { dir },
                    path,
                    bytes: (!dir && !link).then_some(data.EndOfFile as u64),
                    modified: (UNIX_EPOCH - Duration::from_secs(11_644_473_600)).checked_add(
                        Duration::new(ticks / 10_000_000, (ticks % 10_000_000) as u32 * 100),
                    ),
                }) {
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
