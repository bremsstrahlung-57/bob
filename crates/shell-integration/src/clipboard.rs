use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL},
        System::{DataExchange::*, Memory::*},
        UI::{
            Shell::{DragQueryFileW, HDROP},
            WindowsAndMessaging::*,
        },
    },
    core::{Error, Result, w},
};

const HDROP_FORMAT: u32 = 15;
fn effect_format() -> Result<u32> {
    let id = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    if id == 0 {
        Err(Error::from_win32())
    } else {
        Ok(id)
    }
}
fn with_clipboard<T>(action: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe {
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        let result = OpenClipboard(Some(owner)).and_then(|_| {
            let result = action();
            let _ = CloseClipboard();
            result
        });
        let _ = DestroyWindow(owner);
        result
    }
}

struct Block(HGLOBAL);
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalFree(Some(self.0));
        }
    }
}
impl Block {
    fn new(bytes: &[u8]) -> Result<Self> {
        unsafe {
            let block = Self(GlobalAlloc(GMEM_MOVEABLE, bytes.len())?);
            let ptr = GlobalLock(block.0);
            if ptr.is_null() {
                return Err(Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            let _ = GlobalUnlock(block.0);
            Ok(block)
        }
    }
    fn publish(self, format: u32) -> Result<()> {
        unsafe {
            SetClipboardData(format, Some(HANDLE(self.0.0)))?;
        }
        // Windows owns the allocation after SetClipboardData succeeds.
        std::mem::forget(self);
        Ok(())
    }
}

fn file_list(paths: &[PathBuf]) -> Vec<u8> {
    // DROPFILES header with a byte offset of 20 and fWide set.
    let mut bytes = vec![0; 20];
    bytes[0] = 20;
    bytes[16] = 1;
    for path in paths {
        bytes.extend(
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .flat_map(u16::to_le_bytes),
        );
    }
    bytes.extend([0, 0]);
    bytes
}

pub fn write(paths: &[PathBuf], cut: bool) -> Result<()> {
    let format = effect_format()?;
    let names = Block::new(&file_list(paths))?;
    let effect = Block::new(&(if cut { 2u32 } else { 1 }).to_le_bytes())?;
    with_clipboard(|| {
        unsafe {
            EmptyClipboard()?;
        }
        names.publish(HDROP_FORMAT)?;
        effect.publish(format)
    })
}

pub fn read() -> Result<(Vec<PathBuf>, bool)> {
    let format = effect_format()?;
    with_clipboard(|| unsafe {
        let handle = HDROP(GetClipboardData(HDROP_FORMAT)?.0);
        let mut paths = Vec::new();
        for index in 0..DragQueryFileW(handle, u32::MAX, None) {
            let len = DragQueryFileW(handle, index, None);
            let mut name = vec![0; len as usize + 1];
            if len == 0 || DragQueryFileW(handle, index, Some(&mut name)) != len {
                return Err(Error::from_win32());
            }
            let path = PathBuf::from(OsString::from_wide(&name[..len as usize]));
            if !path.is_absolute() || path.file_name().is_none() {
                return Err(windows::Win32::Foundation::E_INVALIDARG.into());
            }
            paths.push(path);
        }
        let mut cut = false;
        if let Ok(handle) = GetClipboardData(format) {
            let block = HGLOBAL(handle.0);
            if GlobalSize(block) >= 4 {
                let ptr = GlobalLock(block);
                if !ptr.is_null() {
                    cut = ptr.cast::<u32>().read_unaligned() == 2;
                    let _ = GlobalUnlock(block);
                }
            }
        }
        Ok((paths, cut))
    })
}

#[test]
fn shell_reads_unicode_paths_without_touching_clipboard() {
    let paths = [
        std::env::temp_dir().join("東京 🦀.txt"),
        std::env::temp_dir().join("two"),
    ];
    let block = Block::new(&file_list(&paths)).unwrap();
    unsafe {
        let drop = HDROP(block.0.0);
        assert_eq!(DragQueryFileW(drop, u32::MAX, None), 2);
        for (i, path) in paths.iter().enumerate() {
            let mut data = vec![0; 32768];
            let n = DragQueryFileW(drop, i as u32, Some(&mut data));
            assert_eq!(OsString::from_wide(&data[..n as usize]), path.as_os_str());
        }
    }
}
