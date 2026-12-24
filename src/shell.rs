//! Windows helpers: open files, show them in Explorer, drives, local time.
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

/// Puts files on the clipboard like Ctrl+C in Explorer: pasting into a folder copies the files,
/// pasting into a text gives `text`.
pub fn copy(files: &[String], text: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    const CF_HDROP: u32 = 15;
    let put = |format: u32, bytes: &[u8]| unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
        GlobalUnlock(h);
        // The clipboard owns the memory from here on.
        !SetClipboardData(format, h).is_null()
    };
    let bytes = |w: Vec<u16>| w.into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    // Another program may hold the clipboard for a moment.
    if !(0..10).any(|_| unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 || { std::thread::sleep(std::time::Duration::from_millis(20)); false }) {
        return false;
    }
    unsafe { EmptyClipboard() };
    let mut ok = put(CF_UNICODETEXT, &bytes(wide(text)));
    if !files.is_empty() {
        // DROPFILES: offset of the list, point (2), non-client flag, wide characters
        let mut drop: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
        files.iter().for_each(|f| drop.extend(bytes(wide(f))));
        drop.extend([0, 0]);
        ok &= put(CF_HDROP, &drop);
    }
    unsafe { CloseClipboard() };
    ok
}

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
    // With the clock change of that day, like Explorer.
    chrono::DateTime::from_timestamp(unix, 0).filter(|_| unix > 0).map_or(String::new(), |d| d.with_timezone(&chrono::Local).format(crate::settings::t("%d.%m.%Y %H:%M", "%Y-%m-%d %H:%M")).to_string())
}

pub fn size(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KB", n as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", n as f64 / 1_073_741_824.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses a window station of its own, so the clipboard of the user is not touched.
    #[test]
    fn copies_files_and_text() {
        use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        use windows_sys::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};
        use windows_sys::Win32::UI::Shell::DragQueryFileW;
        unsafe {
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
            let files = ["D:\\demo\\größe.c".to_string(), "D:\\demo\\b c.h".to_string()];
            assert!(copy(&files, "eins\r\nzwei ü"));
            assert!(OpenClipboard(std::ptr::null_mut()) != 0);
            let drop = GetClipboardData(15);
            assert!(!drop.is_null());
            assert_eq!(DragQueryFileW(drop as _, u32::MAX, std::ptr::null_mut(), 0), 2);
            for (i, f) in files.iter().enumerate() {
                let mut b = [0u16; 260];
                let n = DragQueryFileW(drop as _, i as u32, b.as_mut_ptr(), 260) as usize;
                assert_eq!(String::from_utf16_lossy(&b[..n]), *f);
            }
            let h = GetClipboardData(13);
            let p = GlobalLock(h) as *const u16;
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            assert_eq!(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)), "eins\r\nzwei ü");
            GlobalUnlock(h);
            CloseClipboard();
        }
    }
}
