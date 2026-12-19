//! Process memory statistics (for the status/debug overlay and benchmarks), free disk space and
//! the system's locale.

use std::path::Path;

/// The system's locale tag, such as `zh-CN` (Windows) or `zh_CN.UTF-8` (`LC_ALL`, `LC_MESSAGES`
/// or `LANG` elsewhere).
#[cfg(windows)]
pub fn os_locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is as long as the length passed.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// The system's locale tag, such as `zh-CN` (Windows) or `zh_CN.UTF-8` (`LC_ALL`, `LC_MESSAGES`
/// or `LANG` elsewhere).
#[cfg(not(windows))]
pub fn os_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.is_empty() && v != "C" && v != "POSIX")
    })
}

/// Bytes this user may still write on the drive holding `dir` (or its nearest existing
/// parent). `BIGTEXT_FAKE_FREE` overrides it, for tests. Slow on a dead network share: call it
/// from a worker.
pub fn free_space(dir: &Path) -> Option<u64> {
    if let Some(v) = std::env::var_os("BIGTEXT_FAKE_FREE") {
        return v.to_str()?.parse().ok();
    }
    let dir = dir.ancestors().find(|d| d.is_dir())?;
    space::free(dir)
}

#[cfg(windows)]
mod space {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }

    pub fn free(dir: &std::path::Path) -> Option<u64> {
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut available = 0u64;
        // SAFETY: `wide` is NUL-terminated; the totals it does not need may be null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(available)
    }
}

#[cfg(unix)]
mod space {
    pub fn free(dir: &std::path::Path) -> Option<u64> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a NUL-terminated path and `st` a statvfs to fill.
        let ok = unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0;
        #[allow(clippy::unnecessary_cast)]
        ok.then(|| st.f_bavail as u64 * st.f_frsize as u64)
    }
}

#[cfg(not(any(windows, unix)))]
mod space {
    pub fn free(_dir: &std::path::Path) -> Option<u64> {
        None
    }
}

/// Private (non-file-backed) committed memory of this process in bytes, if available.
pub fn private_bytes() -> Option<u64> {
    imp::private_bytes()
}

/// Peak private memory, if available.
pub fn peak_private_bytes() -> Option<u64> {
    imp::peak_private_bytes()
}

#[cfg(windows)]
mod imp {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
        PrivateUsage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }

    fn counters() -> Option<ProcessMemoryCountersEx> {
        let mut c: ProcessMemoryCountersEx = unsafe { std::mem::zeroed() };
        c.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
        // SAFETY: valid pointer and size; GetCurrentProcess returns a pseudo-handle.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some(c)
    }

    pub fn private_bytes() -> Option<u64> {
        counters().map(|c| c.PrivateUsage as u64)
    }

    pub fn peak_private_bytes() -> Option<u64> {
        counters().map(|c| c.PeakPagefileUsage as u64)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    fn status_kb(key: &str) -> Option<u64> {
        let s = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = s.lines().find(|l| l.starts_with(key))?;
        line.split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|kb| kb * 1024)
    }
    pub fn private_bytes() -> Option<u64> {
        status_kb("RssAnon:")
    }
    pub fn peak_private_bytes() -> Option<u64> {
        status_kb("VmHWM:")
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn private_bytes() -> Option<u64> {
        None
    }
    pub fn peak_private_bytes() -> Option<u64> {
        None
    }
}

/// Seconds east of UTC where this machine is at the instant `unix_secs` — its zone, and whether
/// daylight saving is on there, as the system has them rather than as a table in this program
/// claims. `None` where the system cannot say, which leaves the caller with UTC.
pub fn local_offset(unix_secs: i64) -> Option<i64> {
    zone::offset(unix_secs)
}

/// The instant the parts of a civil date and time name, in seconds since 1970-01-01 UTC. The
/// system's own breaking of a time into those parts is what gives the offset, by [`zone::offset`].
fn civil_secs(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    let day =
        crate::timestamp::days_from_civil(y, mo, d) - crate::timestamp::days_from_civil(1970, 1, 1);
    day * 86_400 + h * 3600 + mi * 60 + s
}

#[cfg(unix)]
mod zone {
    pub fn offset(unix_secs: i64) -> Option<i64> {
        let t = unix_secs as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        // SAFETY: `t` is a time to read and `tm` a struct for the function to fill; it stores no
        // pointer that outlives the call.
        if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return None;
        }
        let local = super::civil_secs(
            tm.tm_year as i64 + 1900,
            tm.tm_mon as i64 + 1,
            tm.tm_mday as i64,
            tm.tm_hour as i64,
            tm.tm_min as i64,
            tm.tm_sec as i64,
        );
        Some(local - unix_secs)
    }
}

#[cfg(windows)]
mod zone {
    /// `SYSTEMTIME` (kernel32.h): eight `WORD`s, with the day of the week in the place the
    /// operating system counts it rather than the calendar's.
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(st: *mut SystemTime);
    }

    pub fn offset(unix_secs: i64) -> Option<i64> {
        let mut st: SystemTime = unsafe { std::mem::zeroed() };
        // SAFETY: `st` is a SYSTEMTIME for the function to fill.
        unsafe { GetLocalTime(&mut st) };
        let local = super::civil_secs(
            st.year as i64,
            st.month as i64,
            st.day as i64,
            st.hour as i64,
            st.minute as i64,
            st.second as i64,
        );
        // The clock is read as it stands now, so an instant named earlier can land a second off it,
        // and every zone in use is a whole number of minutes: rounding to the minute takes the
        // straddle out of the answer.
        Some((local - unix_secs).div_euclid(60) * 60)
    }
}

#[cfg(not(any(windows, unix)))]
mod zone {
    pub fn offset(_unix_secs: i64) -> Option<i64> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn free_space_of_the_temp_drive() {
        let free = super::free_space(&std::env::temp_dir().join("no").join("such").join("dir"));
        assert!(free.is_some_and(|f| f > 0), "{free:?}");
    }

    #[test]
    fn civil_times_reach_the_epoch() {
        assert_eq!(super::civil_secs(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(super::civil_secs(2000, 3, 1, 0, 0, 0), 951_868_800);
        assert_eq!(super::civil_secs(2026, 12, 19, 18, 31, 4), 1_797_705_064);
        // Before the epoch, the same arithmetic runs the other way.
        assert_eq!(super::civil_secs(1969, 12, 31, 18, 30, 0), -19_800);
    }

    #[test]
    fn the_machines_zone_is_a_plausible_offset() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // Every zone in use is a whole number of minutes within fourteen hours of UTC.
        if let Some(off) = super::local_offset(now) {
            assert!(off.abs() <= 14 * 3600 && off % 60 == 0, "{off}");
        }
    }
}
