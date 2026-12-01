//! 系统文件选择框（直接调 Win32，不引入界面库）

use std::path::PathBuf;

#[cfg(windows)]
mod imp {
    use super::PathBuf;

    type Hwnd = isize;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct OpenFileNameW {
        lStructSize: u32,
        hwndOwner: Hwnd,
        hInstance: isize,
        lpstrFilter: *const u16,
        lpstrCustomFilter: *mut u16,
        nMaxCustFilter: u32,
        nFilterIndex: u32,
        lpstrFile: *mut u16,
        nMaxFile: u32,
        lpstrFileTitle: *mut u16,
        nMaxFileTitle: u32,
        lpstrInitialDir: *const u16,
        lpstrTitle: *const u16,
        Flags: u32,
        nFileOffset: u16,
        nFileExtension: u16,
        lpstrDefExt: *const u16,
        lCustData: isize,
        lpfnHook: isize,
        lpTemplateName: *const u16,
        pvReserved: *mut core::ffi::c_void,
        dwReserved: u32,
        FlagsEx: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    fn run(save: bool, filter: &str, title: &str, default_name: &str) -> Option<PathBuf> {
        let mut buf = vec![0u16; 1024];
        if !default_name.is_empty() {
            let n = wide(default_name);
            let len = n.len().min(buf.len());
            buf[..len].copy_from_slice(&n[..len]);
        }

        let filter_w = wide(filter);
        let title_w = wide(title);
        let def_ext = wide("xlsx");

        let mut ofn = OpenFileNameW {
            lStructSize: std::mem::size_of::<OpenFileNameW>() as u32,
            hwndOwner: 0,
            hInstance: 0,
            lpstrFilter: filter_w.as_ptr(),
            lpstrCustomFilter: std::ptr::null_mut(),
            nMaxCustFilter: 0,
            nFilterIndex: 1,
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            lpstrFileTitle: std::ptr::null_mut(),
            nMaxFileTitle: 0,
            lpstrInitialDir: std::ptr::null(),
            lpstrTitle: title_w.as_ptr(),
            Flags: OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
                | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
            nFileOffset: 0,
            nFileExtension: 0,
            lpstrDefExt: if save { def_ext.as_ptr() } else { std::ptr::null() },
            lCustData: 0,
            lpfnHook: 0,
            lpTemplateName: std::ptr::null(),
            pvReserved: std::ptr::null_mut(),
            dwReserved: 0,
            FlagsEx: 0,
        };

        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if ok == 0 {
            return None;
        }

        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..end]);
        if path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(path))
        }
    }

    pub fn open(filter: &str, title: &str) -> Option<PathBuf> {
        run(false, filter, title, "")
    }

    pub fn save(filter: &str, title: &str, default_name: &str) -> Option<PathBuf> {
        run(true, filter, title, default_name)
    }
}

#[cfg(windows)]
pub use imp::{open, save};

#[cfg(not(windows))]
pub fn open(_filter: &str, _title: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn save(_filter: &str, _title: &str, _default: &str) -> Option<PathBuf> {
    None
}