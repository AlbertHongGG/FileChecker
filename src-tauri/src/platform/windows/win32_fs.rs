use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FindClose, FindFirstFileExW, FindNextFileW, GetFileInformationByHandle,
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FINDEX_INFO_LEVELS, FINDEX_SEARCH_OPS, OPEN_EXISTING, WIN32_FIND_DATAW,
};

// FindExInfoBasic = 1, FindExSearchNameMatch = 0, FIND_FIRST_EX_LARGE_FETCH = 2
const FIND_EX_INFO_BASIC: FINDEX_INFO_LEVELS = 1;
const FIND_EX_SEARCH_NAME_MATCH: FINDEX_SEARCH_OPS = 0;
const FIND_FIRST_EX_LARGE_FETCH: u32 = 0x00000002;

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_NO_MORE_FILES: i32 = 18;

/// Converts a Windows path into an extended-length path (`\\?\...` or `\\?\UNC\...`)
/// so Win32 APIs and `std::fs` seamlessly handle paths longer than 260 characters (MAX_PATH).
pub fn to_extended_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") {
        return PathBuf::from(raw.as_ref());
    }

    let normalized = raw.replace('/', "\\");
    if let Some(unc_rest) = normalized.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{}", unc_rest))
    } else if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' {
        PathBuf::from(format!(r"\\?\{}", normalized))
    } else {
        // Relative path: fall back to canonical/current-dir resolution if possible
        if let Ok(abs) = std::fs::canonicalize(path) {
            abs
        } else {
            path.to_path_buf()
        }
    }
}

/// Encodes a path as a null-terminated UTF-16 extended-length path for Win32 wide APIs.
pub fn to_extended_path_wide(path: &Path) -> Vec<u16> {
    let ext = to_extended_path(path);
    OsStr::new(ext.as_os_str())
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// RAII wrapper for Win32 HANDLE to prevent resource leakage.
#[derive(Debug)]
pub struct SafeHandle(pub HANDLE);

impl SafeHandle {
    pub fn new(h: HANDLE) -> Self {
        Self(h)
    }

    pub fn is_valid(&self) -> bool {
        self.0 != INVALID_HANDLE_VALUE && !self.0.is_null()
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for SafeHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

unsafe impl Send for SafeHandle {}
unsafe impl Sync for SafeHandle {}

#[derive(Debug, Clone)]
pub struct RawDirEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_reparse_point: bool,
    pub size: u64,
    pub modified_timestamp: u64,
}

/// Fast Win32 directory iterator using FindFirstFileExW (LargeFetch) with extended-length path support.
/// Distinguishes empty directories from genuine OS errors (e.g. Access Denied).
pub fn read_dir_large_fetch(dir: &Path) -> std::io::Result<Vec<RawDirEntry>> {
    let mut search_path = to_extended_path(dir);
    search_path.push("*");

    let wide_path: Vec<u16> = search_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut find_data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let find_handle = unsafe {
        FindFirstFileExW(
            wide_path.as_ptr(),
            FIND_EX_INFO_BASIC,
            &mut find_data as *mut _ as *mut _,
            FIND_EX_SEARCH_NAME_MATCH,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };

    if find_handle == INVALID_HANDLE_VALUE || find_handle.is_null() {
        let err = std::io::Error::last_os_error();
        if matches!(
            err.raw_os_error(),
            Some(ERROR_FILE_NOT_FOUND) | Some(ERROR_NO_MORE_FILES)
        ) {
            return Ok(Vec::new());
        }
        return Err(err);
    }

    struct FindGuard(HANDLE);
    impl Drop for FindGuard {
        fn drop(&mut self) {
            unsafe {
                FindClose(self.0);
            }
        }
    }
    let _guard = FindGuard(find_handle);

    let mut entries = Vec::with_capacity(32);

    loop {
        let name_len = find_data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(find_data.cFileName.len());

        let is_dot = name_len == 1 && find_data.cFileName[0] == b'.' as u16;
        let is_dotdot = name_len == 2
            && find_data.cFileName[0] == b'.' as u16
            && find_data.cFileName[1] == b'.' as u16;

        if !is_dot && !is_dotdot && name_len > 0 {
            let name = String::from_utf16_lossy(&find_data.cFileName[..name_len]);
            let is_dir = (find_data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
            let is_reparse_point = (find_data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
            let size = if is_dir {
                0
            } else {
                ((find_data.nFileSizeHigh as u64) << 32) | (find_data.nFileSizeLow as u64)
            };

            let ft = ((find_data.ftLastWriteTime.dwHighDateTime as u64) << 32)
                | (find_data.ftLastWriteTime.dwLowDateTime as u64);

            // Convert Windows FILETIME (100-nanosecond intervals since January 1, 1601) to Unix timestamp (ms)
            let modified_timestamp = if ft >= 116_444_736_000_000_000 {
                (ft - 116_444_736_000_000_000) / 10_000
            } else {
                0
            };

            entries.push(RawDirEntry {
                name,
                is_dir,
                is_reparse_point,
                size,
                modified_timestamp,
            });
        }

        let next = unsafe { FindNextFileW(find_handle, &mut find_data) };
        if next == 0 {
            break;
        }
    }

    Ok(entries)
}

/// Retrieve the 48-bit NTFS File Reference Number (Record Index) of a directory.
pub fn get_directory_frn(path: &Path) -> Option<u64> {
    let wide_path = to_extended_path_wide(path);

    let h = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };

    if h == INVALID_HANDLE_VALUE || h.is_null() {
        return None;
    }

    let safe_h = SafeHandle::new(h);
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(safe_h.handle(), &mut info) };
    if ok != 0 {
        let full_frn = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
        let record_num = full_frn & 0x0000_FFFF_FFFF_FFFF;
        Some(record_num)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_extended_path_formats() {
        assert_eq!(
            to_extended_path(Path::new(r"C:\Users\Test\file.txt")),
            PathBuf::from(r"\\?\C:\Users\Test\file.txt")
        );
        assert_eq!(
            to_extended_path(Path::new("C:/Users/Test/file.txt")),
            PathBuf::from(r"\\?\C:\Users\Test\file.txt")
        );
        assert_eq!(
            to_extended_path(Path::new(r"\\server\share\dir")),
            PathBuf::from(r"\\?\UNC\server\share\dir")
        );
        assert_eq!(
            to_extended_path(Path::new(r"\\?\C:\Already\Extended")),
            PathBuf::from(r"\\?\C:\Already\Extended")
        );
    }
}
