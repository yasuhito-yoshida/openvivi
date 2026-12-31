#[cfg(windows)]
use std::{ffi::c_void, path::PathBuf};

#[cfg(windows)]
mod native {
    use super::*;
    use std::{mem::size_of, os::windows::ffi::OsStrExt};

    type Handle = *mut c_void;
    #[repr(C)]
    struct OpenFileNameW {
        size: u32,
        owner: Handle,
        instance: Handle,
        filter: *const u16,
        custom_filter: *mut u16,
        max_custom_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        extension_offset: u16,
        default_extension: *const u16,
        custom_data: isize,
        hook: Option<unsafe extern "system" fn() -> isize>,
        template_name: *const u16,
        reserved: *mut c_void,
        reserved_value: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(info: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(info: *mut OpenFileNameW) -> i32;
        fn CommDlgExtendedError() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> Handle;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn dialog(
        save: bool,
        initial: Option<PathBuf>,
        name: Option<&str>,
    ) -> Result<Option<PathBuf>, String> {
        let mut filter = wide("すべてのファイル (*.*)");
        filter.pop();
        filter.extend(wide("*.*"));
        filter.pop();
        filter.extend(wide("テキストドキュメント (*.txt)"));
        filter.pop();
        filter.extend(wide("*.txt"));
        filter.pop();
        filter.extend(wide("Markdown (*.md;*.markdown)"));
        filter.pop();
        filter.extend(wide("*.md;*.markdown"));
        filter.push(0);

        let mut file = vec![0u16; 32768];
        if let Some(name) = name {
            let chars: Vec<u16> = name.encode_utf16().take(file.len() - 1).collect();
            file[..chars.len()].copy_from_slice(&chars);
        }
        let dir = initial.map(|p| {
            let mut s: Vec<u16> = p.as_os_str().encode_wide().collect();
            s.push(0);
            s
        });
        let title = wide(if save { "保存" } else { "開く" });
        let mut info = OpenFileNameW {
            size: size_of::<OpenFileNameW>() as u32,
            owner: unsafe { GetActiveWindow() },
            instance: std::ptr::null_mut(),
            filter: filter.as_ptr(),
            custom_filter: std::ptr::null_mut(),
            max_custom_filter: 0,
            filter_index: 1,
            file: file.as_mut_ptr(),
            max_file: file.len() as u32,
            file_title: std::ptr::null_mut(),
            max_file_title: 0,
            initial_dir: dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
            title: title.as_ptr(),
            flags: 0x0008
                | 0x80000
                | if save {
                    0x0002 | 0x0004
                } else {
                    0x1000 | 0x0800
                },
            file_offset: 0,
            extension_offset: 0,
            default_extension: std::ptr::null(),
            custom_data: 0,
            hook: None,
            template_name: std::ptr::null(),
            reserved: std::ptr::null_mut(),
            reserved_value: 0,
            flags_ex: 0,
        };
        let accepted = unsafe {
            if save {
                GetSaveFileNameW(&mut info)
            } else {
                GetOpenFileNameW(&mut info)
            }
        };
        if accepted == 0 {
            let code = unsafe { CommDlgExtendedError() };
            return if code == 0 {
                Ok(None)
            } else {
                Err(format!("Windows標準ファイルダイアログのエラー {code:#x}"))
            };
        }
        let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Ok(Some(PathBuf::from(String::from_utf16_lossy(&file[..end]))))
    }

    pub(super) fn open(initial: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
        dialog(false, initial, None)
    }
    pub(super) fn save(
        initial: Option<PathBuf>,
        name: Option<&str>,
    ) -> Result<Option<PathBuf>, String> {
        dialog(true, initial, name)
    }
}

#[cfg(windows)]
pub(super) fn open(initial: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    native::open(initial)
}
#[cfg(windows)]
pub(super) fn save(
    initial: Option<PathBuf>,
    name: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    native::save(initial, name)
}
