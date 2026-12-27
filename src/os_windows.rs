use std::{os::windows::{io::AsRawHandle, process::CommandExt}, process::{Child, Command}, sync::OnceLock};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, COLORREF, HANDLE, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::{ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMNCRP_ENABLED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND},
        Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC},
        System::{
            Memory::{GetProcessHeap, HeapCompact, HEAP_FLAGS},
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
            Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RegGetValueW, RRF_RT_REG_SZ},
            Threading::{
                GetCurrentProcess, GetCurrentProcessId, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, SetProcessWorkingSetSize, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
                PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
            },
        },
        UI::{
            Controls::MARGINS,
            Shell::{SHQueryUserNotificationState, ShellExecuteW, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
            WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, SetWindowLongPtrW, UpdateLayeredWindow, GWL_EXSTYLE, GWL_STYLE, ULW_ALPHA, WS_EX_LAYERED, SW_SHOWNORMAL, WS_CAPTION, WS_MAXIMIZE},
        },
    },
};

/// A game or video over the whole screen. Windows itself only notices some of them (above all not those in a borderless window), so the
/// window in front is measured as well: does it cover its monitor, taskbar included?
pub fn fullscreen_app_in_front() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if w.is_invalid() || pid == 0 || pid == GetCurrentProcessId() { return false; }
        if matches!(SHQueryUserNotificationState(), Ok(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)) { return true; }
        let mut name = [0u16; 64];
        let n = GetClassNameW(w, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        // the desktop, the start menu, the task switcher and the lock screen are as big, but no games
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging", "LockScreenBackstopFrame"].contains(&class.as_str()) { return false; }
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        if GetWindowRect(w, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return false; }
        let s = m.rcMonitor;
        let covers = r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom;
        // a normal window that is only maximized while the taskbar hides itself has a title bar
        let style = GetWindowLongPtrW(w, GWL_STYLE) as u32;
        covers && IsWindowVisible(w).as_bool() && !(style & WS_CAPTION.0 == WS_CAPTION.0 && style & WS_MAXIMIZE.0 != 0)
    }
}
/// Memory VOISIFY itself holds, in bytes, counted like the Task Manager does.
pub fn memory() -> u64 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    unsafe {
        let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb).is_ok() && c.PrivateWorkingSetSize > 0 { return c.PrivateWorkingSetSize as u64; }
        let mut c = PROCESS_MEMORY_COUNTERS::default();
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        c.WorkingSetSize as u64
    }
}
pub fn rest_player(pid: u32) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA};
    if pid == 0 { return; }
    unsafe { if let Ok(p) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) { let _ = SetProcessWorkingSetSize(p, usize::MAX, usize::MAX); let _ = CloseHandle(p); } }
}
/// Hands everything that is not in use right now back to Windows. What is needed again comes back by itself.
pub fn rest() { trim(); unsafe { let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } }

/// Lower priority and Windows' efficiency mode for the interface. The sound is another process and keeps its priority.
pub fn efficiency_mode(on: bool) {
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), if on { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
        let bit = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
        let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: bit, StateMask: bit };
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &s as *const _ as *const _, std::mem::size_of_val(&s) as u32);
    }
}

/// Rounded corners and the system shadow for a window that draws its own title bar. The small window does without: see `float`.
pub fn dress(hwnd: isize, small: bool) {
    unsafe {
        let h = HWND(hwnd as *mut _);
        let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: !small as i32, cyBottomHeight: 0 });
        let set = |what, v: i32| { let _ = DwmSetWindowAttribute(h, what, &v as *const _ as *const _, 4); };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, if small { DWMWCP_DONOTROUND.0 } else { DWMWCP_ROUND.0 });
        set(DWMWA_NCRENDERING_POLICY, if small { DWMNCRP_DISABLED.0 } else { DWMNCRP_ENABLED.0 });
        let e = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if !small && e & WS_EX_LAYERED.0 as isize != 0 { SetWindowLongPtrW(h, GWL_EXSTYLE, e & !(WS_EX_LAYERED.0 as isize)); }
    }
}
/// Shows a picture as the window, mixed into whatever is behind it by the alpha of every pixel: corners as round as you like, and smooth.
pub fn float(hwnd: isize, px: &[u32], w: usize) -> bool {
    unsafe {
        let hw = HWND(hwnd as *mut _);
        let e = GetWindowLongPtrW(hw, GWL_EXSTYLE);
        if e & WS_EX_LAYERED.0 as isize == 0 { SetWindowLongPtrW(hw, GWL_EXSTYLE, e | WS_EX_LAYERED.0 as isize); }
        // the window can be a pixel bigger than what is drawn; the rest of it stays see-through
        let (mut r, mut o) = (RECT::default(), POINT::default());
        if GetWindowRect(hw, &mut r).is_err() || !ClientToScreen(hw, &mut o).as_bool() { return false; }
        let (ww, wh, h) = (r.right - r.left, r.bottom - r.top, px.len() / w);
        let (ox, oy) = ((o.x - r.left).max(0) as usize, (o.y - r.top).max(0) as usize);
        if ww <= 0 || wh <= 0 { return false; }
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: ww, biHeight: -wh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mut ok = false;
        if let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let to = std::slice::from_raw_parts_mut(bits as *mut u32, (ww * wh) as usize);
            for y in 0..h.min(wh as usize - oy.min(wh as usize)) { let n = w.min(ww as usize - ox.min(ww as usize)); let at = (y + oy) * ww as usize + ox; to[at..at + n].copy_from_slice(&px[y * w..y * w + n]); }
            let old = SelectObject(dc, b.into());
            let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            ok = UpdateLayeredWindow(hw, None, None, Some(&SIZE { cx: ww, cy: wh }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&how), ULW_ALPHA).is_ok();
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ok
    }
}
/// Seconds this PC's clock is ahead of UTC.
pub fn zone() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut z = TIME_ZONE_INFORMATION::default();
    let summer = unsafe { GetTimeZoneInformation(&mut z) } == 2;
    -((z.Bias + if summer { z.DaylightBias } else { z.StandardBias }) as i64) * 60
}
/// Waits for the screen's next refresh, so movement is even.
pub fn wait_for_refresh() {
    unsafe { let _ = DwmFlush(); }
}

pub fn open(url: &str) -> Result<(), String> {
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 { Ok(()) } else { Err("Windows could not open the browser.".into()) }
}

/// Gives freed memory back to Windows instead of keeping it for later.
pub fn trim() { unsafe { if let Ok(h) = GetProcessHeap() { HeapCompact(h, HEAP_FLAGS(0)); } } }

/// Whether Windows starts VOISIFY: the installer can change that too.
pub fn autostarts() -> bool {
    let mut n = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), w!("VOISIFY"), RRF_RT_REG_SZ, None, None, Some(&mut n)).is_ok() }
}
pub fn autostart(on: bool) {
    let (key, name) = (w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), w!("VOISIFY"));
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let v: Vec<u16> = format!("\"{}\" --tray", exe.display()).encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(v.as_ptr() as *const _), v.len() as u32 * 2);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
        }
    }
}

/// No console window, and Windows ends the child when VOISIFY ends, however it ends.
/// No console window, and for the player its own priority: a program started by one in efficiency mode would inherit the low one.
pub fn background(c: &mut Command, sound: bool) { c.creation_flags(0x0800_0000 | if sound { ABOVE_NORMAL_PRIORITY_CLASS.0 } else { NORMAL_PRIORITY_CLASS.0 }); }
pub fn adopt(child: &Child) {
    static JOB: OnceLock<usize> = OnceLock::new();
    unsafe {
        let job = *JOB.get_or_init(|| {
            let Ok(j) = CreateJobObjectW(None, PCWSTR::null()) else { return 0 };
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as *const _, std::mem::size_of_val(&i) as u32);
            j.0 as usize
        });
        if job != 0 { let _ = AssignProcessToJobObject(HANDLE(job as *mut _), HANDLE(child.as_raw_handle())); }
        // never slowed down to save power, even without a window
        let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
        let _ = SetProcessInformation(HANDLE(child.as_raw_handle()), ProcessPowerThrottling, &s as *const _ as *const _, std::mem::size_of_val(&s) as u32);
    }
}

const TARGET: PCWSTR = w!("VOISIFY/spotify-refresh-token");
pub fn secret_get() -> Option<String> {
    unsafe {
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        CredReadW(TARGET, CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let bytes = std::slice::from_raw_parts((*p).CredentialBlob, (*p).CredentialBlobSize as usize).to_vec();
        CredFree(p as *const _);
        String::from_utf8(bytes).ok()
    }
}
pub fn secret_set(value: &str) -> Result<(), String> {
    let mut blob = value.as_bytes().to_vec();
    let c = CREDENTIALW { Type: CRED_TYPE_GENERIC, TargetName: PWSTR(TARGET.0 as *mut _), CredentialBlobSize: blob.len() as u32, CredentialBlob: blob.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE, ..Default::default() };
    unsafe { CredWriteW(&c, 0) }.map_err(|e| e.message())
}
pub fn secret_clear() { let _ = unsafe { CredDeleteW(TARGET, CRED_TYPE_GENERIC, None) }; }


#[cfg(test)]
mod tests {
    #[test]
    fn secret_round_trip() {
        super::secret_set("AQ-token_1").unwrap();
        assert_eq!(super::secret_get().as_deref(), Some("AQ-token_1"));
        super::secret_clear();
        assert_eq!(super::secret_get(), None);
    }
    /// Needs a screen; `VOISIFY_TEST_GAME` is tests/game.c as a program.
    #[test]
    #[ignore]
    fn sees_games() {
        for (how, full) in [("window", false), ("maximized", false), ("borderless", true)] {
            let mut c = std::process::Command::new(std::env::var("VOISIFY_TEST_GAME").unwrap()).arg(how).spawn().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let seen = super::fullscreen_app_in_front();
            let _ = c.wait();
            println!("{how}: {seen}");
            assert_eq!(seen, full, "{how}");
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!super::fullscreen_app_in_front());
        super::rest();
        println!("VOISIFY's own memory: {} KB", super::memory() / 1024);
        assert!(super::memory() > 100 << 10);
    }
}
