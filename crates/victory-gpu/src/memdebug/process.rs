//! The process's memory for the `tick` line (`crate::memdebug`).

/// A `VmRSS:`-style field of `/proc/self/status`, in bytes.
fn status_bytes(status: &str, key: &str) -> Option<u64> {
    let rest = status.lines().find_map(|l| l.strip_prefix(key))?;
    let kb = rest
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse::<u64>()
        .ok()?;
    Some(kb << 10)
}

/// Whether this runs under Wine (its `ntdll` says its version): only there
/// is drive Z: the root of the Linux files.
fn under_wine() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    static WINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: a module every process has, and a name ending in a zero.
    *WINE.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    })
}

/// The process's memory: working set and its peak, commit and its peak
/// (Windows' numbers, under Wine too), and under Wine the resident set and
/// its peak as Linux counts them (`n/d` on Windows).
pub(super) fn fields() -> String {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: our own process and a sized structure.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    let mb = |b: usize| b >> 20;
    let status = if under_wine() {
        std::fs::read_to_string(r"Z:\proc\self\status").unwrap_or_default()
    } else {
        String::new()
    };
    let linux =
        |key: &str| status_bytes(&status, key).map_or("n/d".to_owned(), |b| (b >> 20).to_string());
    format!(
        "ws_mb={} ws_peak_mb={} commit_mb={} commit_peak_mb={} rss_mb={} rss_peak_mb={}",
        mb(c.WorkingSetSize),
        mb(c.PeakWorkingSetSize),
        mb(c.PagefileUsage),
        mb(c.PeakPagefileUsage),
        linux("VmRSS:"),
        linux("VmHWM:")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_status_fields_read_in_bytes() {
        let status = "Name:\tgame.exe\nVmHWM:\t 18874368 kB\nVmRSS:\t  9437184 kB\n";
        assert_eq!(status_bytes(status, "VmRSS:"), Some(9 << 30));
        assert_eq!(status_bytes(status, "VmHWM:"), Some(18 << 30));
        assert_eq!(status_bytes(status, "VmSwap:"), None);
    }
}
