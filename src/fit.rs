//! The window always opens completely inside the display (13 to 27 inch, any scaling) and is
//! brought back inside when it lands on another display.
use eframe::egui;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{CallWindowProcW, GetWindowLongPtrW, GetWindowRect, IsIconic, IsZoomed, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, GWLP_WNDPROC, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOZORDER, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_EXITSIZEMOVE, WM_SETTINGCHANGE, WNDPROC};

/// Size for which the content is designed.
pub const DESIGN: [f32; 2] = [1280.0, 820.0];

/// Window size (without frame) for a work area: large, but with a visible margin on all sides.
pub fn size_for(work: [f32; 2]) -> [f32; 2] {
    // 40 units for the title bar
    [(work[0] * 0.8).clamp(320.0, 1500.0), ((work[1] - 40.0) * 0.86).clamp(240.0, 1000.0)]
}

/// Scale of the content for a window size.
pub fn zoom_for(window: [f32; 2]) -> f32 {
    (window[0] / DESIGN[0]).min(window[1] / DESIGN[1]).clamp(0.7, 1.2)
}

/// Start position and size in logical units on the primary display.
pub fn start() -> ([f32; 2], [f32; 2]) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut r: RECT = std::mem::zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) == 0 {
            return ([40.0, 40.0], [900.0, 560.0]);
        }
        let k = GetDpiForSystem().max(96) as f32 / 96.0;
        let work = [(r.right - r.left) as f32 / k, (r.bottom - r.top) as f32 / k];
        let s = size_for(work);
        ([r.left as f32 / k + (work[0] - s[0]) / 2.0, r.top as f32 / k + (work[1] - 40.0 - s[1]) / 2.0], s)
    }
}

/// Moves and shrinks `win` so that it lies inside `work`.
pub fn inside(win: [i32; 4], work: [i32; 4]) -> [i32; 4] {
    let w = (win[2] - win[0]).min(work[2] - work[0]);
    let h = (win[3] - win[1]).min(work[3] - work[1]);
    let x = win[0].clamp(work[0], work[2] - w);
    let y = win[1].clamp(work[1], work[3] - h);
    [x, y, x + w, y + h]
}

static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// egui draws no frame when the user lets go of a dragged window; without a frame nothing would be checked.
unsafe extern "system" fn hook(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let original = std::mem::transmute::<isize, WNDPROC>(ORIGINAL.load(Ordering::Acquire));
    let result = CallWindowProcW(original, hwnd, msg, w, l);
    if matches!(msg, WM_EXITSIZEMOVE | WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE) {
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }
    result
}

/// Remembers the display; when it, its size or its scaling changes, the window is fitted again.
#[derive(Default)]
pub struct Guard {
    last: Option<(isize, [i32; 4], u32)>,
}

impl Guard {
    /// Call in every frame.
    pub fn check(&mut self, hwnd: isize, ctx: &egui::Context) {
        let h = hwnd as HWND;
        unsafe {
            if CTX.set(ctx.clone()).is_ok() {
                // On the thread of the window, so no message arrives between the two steps.
                ORIGINAL.store(GetWindowLongPtrW(h, GWLP_WNDPROC), Ordering::Release);
                SetWindowLongPtrW(h, GWLP_WNDPROC, hook as *const () as isize);
            }
            if IsIconic(h) != 0 || IsZoomed(h) != 0 {
                return;
            }
            let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let mut r: RECT = std::mem::zeroed();
            if GetMonitorInfoW(mon, &mut mi) == 0 || GetWindowRect(h, &mut r) == 0 {
                return;
            }
            let work = [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom];
            // Windows resizes the window for the new scaling only after it has arrived there.
            let now = (mon as isize, work, GetDpiForWindow(h));
            if self.last == Some(now) {
                return;
            }
            if self.last.is_some() && GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0 {
                return; // still being dragged, the end of it is reported
            }
            let win = [r.left, r.top, r.right, r.bottom];
            let to = inside(win, work);
            if to != win {
                SetWindowPos(h, std::ptr::null_mut(), to[0], to[1], to[2] - to[0], to[3] - to[1], SWP_NOZORDER | SWP_NOACTIVATE);
            }
            self.last = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_typical_displays() {
        // Work areas in logical units: 13" (150/200 %), 16", 19", 24", 27", 27" 4K at 150 %
        for w in [[1280.0, 672.0], [960.0, 552.0], [1536.0, 912.0], [1280.0, 976.0], [1920.0, 1032.0], [2560.0, 1392.0], [2560.0, 1392.0]] {
            let s = size_for(w);
            assert!(s[0] <= w[0] * 0.95 && s[1] + 40.0 <= w[1] * 0.95, "{w:?} -> {s:?}");
            let z = zoom_for(s);
            assert!(s[0] / z >= 900.0 && s[1] / z >= 600.0, "content too small: {w:?} zoom {z}");
        }
    }

    #[test]
    fn comes_back_inside() {
        let work = [0, 0, 1920, 1032];
        assert_eq!(inside([1500, 900, 2700, 1700], work), [720, 232, 1920, 1032]);
        assert_eq!(inside([-50, -50, 3000, 2000], work), work);
        assert_eq!(inside([100, 100, 900, 700], work), [100, 100, 900, 700]);
    }
}
