//! Windows helpers: open files, show them in Explorer, drives, local time.
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{FileTimeToLocalFileTime, GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain([0]).collect()
}

/// Opens a file with its default program (like a double click in Explorer).
pub fn open(path: &str) -> bool {
    let (p, op) = (wide(path), wide("open"));
    unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) as isize > 32 }
}

pub fn reveal(path: &str) {
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Local fixed and removable drives, e.g. "C:\".
pub fn drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| matches!(unsafe { GetDriveTypeW(wide(d).as_ptr()) }, 2 | 3))
        .collect()
}

pub fn date(unix: i64) -> String {
    if unix <= 0 {
        return String::new();
    }
    let ticks = (unix as u64 + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    unsafe {
        let mut local: FILETIME = std::mem::zeroed();
        let mut s: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToLocalFileTime(&ft, &mut local) == 0 || FileTimeToSystemTime(&local, &mut s) == 0 {
            return String::new();
        }
        format!("{:02}.{:02}.{} {:02}:{:02}", s.wDay, s.wMonth, s.wYear, s.wHour, s.wMinute)
    }
}

pub fn size(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KB", n as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", n as f64 / 1_073_741_824.0),
    }
}
