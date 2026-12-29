//! Keeps Explorer's taskbar and shell flyouts from showing through the blackout.
//! They can sit in a shell layer above every topmost window, so covering them is not enough.

use oled_saver::core::ScreenRect;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
    ShowWindow, SW_HIDE, SW_SHOWNA,
};

// Survives a crash, so the next start can bring the taskbar back.
fn marker() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("OLEDSaverRust")
        .join("taskbar.hidden")
}

// Collected up front: showing or hiding a window reorders the list being walked.
unsafe fn taskbars() -> Vec<HWND> {
    let mut windows = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut previous = HWND::default();
        while let Ok(window) = FindWindowExW(None, previous, class, PCWSTR::null()) {
            windows.push(window);
            previous = window;
        }
    }
    windows
}

/// Hides the taskbars that live on a blacked-out area. Safe to call repeatedly.
pub unsafe fn hide(covered: &[ScreenRect]) {
    for window in taskbars() {
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !IsWindowVisible(window).as_bool()
            || !GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .as_bool()
        {
            continue;
        }
        let area = monitor.rcMonitor;
        let (x, y) = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        if covered
            .iter()
            .any(|r| (r.left..=r.right).contains(&x) && (r.top..=r.bottom).contains(&y))
        {
            let marker = marker();
            if let Some(folder) = marker.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(marker, []);
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

/// Shows the taskbar again if this app (or a previous run of it) hid it.
pub fn restore() {
    let marker = marker();
    if marker.exists() {
        unsafe {
            for window in taskbars() {
                let _ = ShowWindow(window, SW_SHOWNA);
            }
        }
        let _ = std::fs::remove_file(marker);
    }
}

/// Closes an open Start menu, Search or system flyout the same way the user would.
pub unsafe fn close_shell_flyout() {
    let window = GetForegroundWindow();
    let mut class = [0u16; 64];
    let length = GetClassNameW(window, &mut class).max(0) as usize;
    if !matches!(
        String::from_utf16_lossy(&class[..length]).as_str(),
        "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "ControlCenterWindow"
    ) {
        return;
    }
    let mut process = 0;
    GetWindowThreadProcessId(window, Some(&mut process));
    // A store game can use the same window class, so only the Windows shell gets the key.
    if !oled_saver::watchers::process_names()
        .get(&process)
        .is_some_and(|name| {
            matches!(
                name.as_str(),
                "explorer"
                    | "searchhost"
                    | "shellexperiencehost"
                    | "shellhost"
                    | "startmenuexperiencehost"
            )
        })
    {
        return;
    }
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let _ = SendInput(
        &[key(Default::default()), key(KEYEVENTF_KEYUP)],
        std::mem::size_of::<INPUT>() as i32,
    );
}
