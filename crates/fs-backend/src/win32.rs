use super::*;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    time::{Duration, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE},
        Storage::FileSystem::*,
    },
    core::HSTRING,
};

struct Search(HANDLE);
impl Drop for Search {
    fn drop(&mut self) {
        unsafe {
            let _ = FindClose(self.0);
        }
    }
}

pub struct Win32;
impl Backend for Win32 {
    fn visit(&self, folder: &Path, emit: &mut dyn FnMut(Entry) -> bool) -> io::Result<()> {
        let pattern = HSTRING::from(folder.canonicalize()?.join("*").as_os_str());
        let mut data = WIN32_FIND_DATAW::default();
        // The pattern and output buffer live through each synchronous call.
        let handle = unsafe {
            FindFirstFileExW(
                &pattern,
                FindExInfoBasic,
                (&raw mut data).cast(),
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        let search = match handle {
            Ok(handle) => Search(handle),
            Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() && folder.is_dir() => {
                return Ok(());
            }
            Err(_) => return Standard.visit(folder, emit),
        };
        loop {
            let len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let raw = OsString::from_wide(&data.cFileName[..len]);
            if raw != "." && raw != ".." {
                let name = raw.to_string_lossy().into_owned();
                let path = folder.join(&raw);
                let attributes = data.dwFileAttributes;
                let dir = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
                let time = data.ftLastWriteTime;
                let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
                let size = (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow);
                let entry = Entry {
                    key: name.to_lowercase(),
                    hidden: name.starts_with('.') || attributes & FILE_ATTRIBUTE_HIDDEN.0 != 0,
                    name,
                    dir: if link { path.is_dir() } else { dir },
                    path,
                    bytes: (!dir && !link).then_some(size),
                    modified: (UNIX_EPOCH - Duration::from_secs(11_644_473_600)).checked_add(
                        Duration::new(ticks / 10_000_000, (ticks % 10_000_000) as u32 * 100),
                    ),
                };
                if !emit(entry) {
                    return Ok(());
                }
            }
            if let Err(error) = unsafe { FindNextFileW(search.0, &mut data) } {
                return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                    Ok(())
                } else {
                    Err(error.into())
                };
            }
        }
    }
}
