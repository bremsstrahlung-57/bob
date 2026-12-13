use gpui::RenderImage;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::*,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, PCSTR, Result, w},
};

pub fn apartment<T>(run: impl FnOnce() -> Result<T>) -> Result<T> {
    // The shell interfaces and their menu owner must stay on one STA thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let result = run();
    unsafe { CoUninitialize() };
    result
}

pub fn icon(path: &Path) -> Option<Arc<RenderImage>> {
    // The shell returns BGRA, which is also GPUI's pixel order.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: 32, cy: 32 }, SIIGBF_ICONONLY)
            .ok()?;
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; 32 * 32 * 4];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        _ = DeleteDC(dc);
        _ = DeleteObject(bitmap.into());
        if lines == 0 {
            return None;
        }
        let frame = image::Frame::new(image::RgbaImage::from_raw(32, 32, pixels)?);
        Some(Arc::new(RenderImage::new(vec![frame])))
    }
}

struct IdList(*mut Common::ITEMIDLIST);

pub fn seven_zip() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Registry::*;
    let mut path = [0u16; 1024];
    let mut bytes = size_of_val(&path) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\7-Zip"),
            w!("Path"),
            RRF_RT_REG_SZ,
            None,
            Some(path.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = path.iter().position(|&c| c == 0)?;
    Some(std::ffi::OsString::from_wide(&path[..end]).into())
}
impl Drop for IdList {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

fn context(folder: &Path, paths: &[PathBuf], owner: HWND) -> Result<IContextMenu> {
    unsafe {
        if paths.is_empty() {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None)?;
            let dir: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
            let view: IShellView = dir.CreateViewObject(owner)?;
            return view.GetItemObject(SVGIO_BACKGROUND);
        }
        let mut lists = Vec::new();
        for path in paths {
            let mut pidl = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut pidl, 0, None)?;
            lists.push(IdList(pidl));
        }
        let pointers = lists.iter().map(|p| p.0.cast_const()).collect::<Vec<_>>();
        SHCreateShellItemArrayFromIDLists(&pointers)?.BindToHandler(None, &BHID_SFUIObject)
    }
}

unsafe extern "system" fn forward(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // Explorer extensions populate submenus and draw icons through these messages.
    unsafe {
        if matches!(
            msg,
            WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
        ) {
            let menu = &*(data as *const IContextMenu);
            if let Ok(ext) = menu.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                if ext.HandleMenuMsg2(msg, wp, lp, Some(&mut result)).is_ok() {
                    return result;
                }
            } else if let Ok(ext) = menu.cast::<IContextMenu2>()
                && ext.HandleMenuMsg(msg, wp, lp).is_ok()
            {
                return LRESULT(0);
            }
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

pub fn show(folder: &Path, paths: &[PathBuf]) -> Result<bool> {
    apartment(|| unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt)?;
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP,
            pt.x,
            pt.y,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        let result = show_at(owner, pt, folder, paths);
        _ = DestroyWindow(owner);
        result
    })
}

fn show_at(owner: HWND, pt: POINT, folder: &Path, paths: &[PathBuf]) -> Result<bool> {
    let menu = context(folder, paths, owner)?;
    unsafe {
        let popup = CreatePopupMenu()?;
        let status = menu.QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL);
        if status.is_err() {
            _ = DestroyMenu(popup);
            return Err(status.into());
        }
        // The subclass borrows menu only during the synchronous popup loop.
        let attached = SetWindowSubclass(
            owner,
            Some(forward),
            1,
            (&menu as *const IContextMenu) as usize,
        );
        _ = SetForegroundWindow(owner);
        let choice = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            owner,
            None,
        )
        .0;
        if attached.as_bool() {
            _ = RemoveWindowSubclass(owner, Some(forward), 1);
        }
        _ = DestroyMenu(popup);
        if choice == 0 {
            return Ok(false);
        }
        let command = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: owner,
            lpVerb: PCSTR((choice - 1) as usize as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        menu.InvokeCommand(&command)?;
        Ok(true)
    }
}
