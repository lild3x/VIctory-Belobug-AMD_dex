//! A report's file, written as it goes: what is written stays if the
//! writer faults half way.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_ALWAYS, WriteFile,
};

/// An open report: appended to, so a second crash adds to the first.
pub(super) struct ReportFile(HANDLE);

impl ReportFile {
    /// Opens (or makes) the file at `path`, NUL-terminated UTF-16.
    pub(super) fn open(path: &[u16]) -> Option<Self> {
        if path.last() != Some(&0) {
            return None;
        }
        // SAFETY: a NUL-terminated path; no security attributes or template.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                FILE_APPEND_DATA,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then_some(ReportFile(handle))
    }

    /// Writes `bytes`; stops at the first failure (a full disk).
    pub(super) fn write(&self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let mut done = 0u32;
            let n = bytes.len().min(1 << 20) as u32;
            // SAFETY: `n` bytes of `bytes` are readable; synchronous handle.
            let ok =
                unsafe { WriteFile(self.0, bytes.as_ptr(), n, &mut done, std::ptr::null_mut()) };
            if ok == 0 || done == 0 {
                return;
            }
            bytes = &bytes[done as usize..];
        }
    }
}

impl Drop for ReportFile {
    fn drop(&mut self) {
        // SAFETY: opened by `open`.
        unsafe { CloseHandle(self.0) };
    }
}

/// `path` as a NUL-terminated UTF-16 string.
pub(super) fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
