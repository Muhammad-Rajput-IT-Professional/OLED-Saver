use crate::renderer::{self, GdiPlusSession};
use crate::ui_layout::Layout;
use oled_saver::core::{
    controller_has_input, effective_display_selection, inactivity_ms, is_notification_popup,
    parse_raw_keyboard_make, parse_raw_mouse, split_panel_bounds, BlackoutZOrder, ScreenRect,
    SessionActivity, WakeDecision, WakeGuard, WakeReason,
};
use oled_saver::diagnostics;
use oled_saver::settings::AppSettings;
use oled_saver::update::parse_latest_release;
use oled_saver::watchers::{self, ActivitySnapshot, MediaTracker};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    BOOL, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DrawTextW, EndPaint, EnumDisplayMonitors, GetMonitorInfoW,
    GetStockObject, GetSysColor, MapWindowPoints, RedrawWindow, RestoreDC, SaveDC, SelectObject,
    SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor, COLOR_WINDOW, COLOR_WINDOWTEXT, DC_BRUSH,
    DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, HMONITOR, MONITORINFOEXW, OPAQUE,
    RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, TRANSPARENT,
};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, MonitorFromWindow, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, HFONT, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS,
};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows::Win32::UI::Accessibility::{
    SetWinEventHook, UnhookWinEvent, HCF_HIGHCONTRASTON, HIGHCONTRASTW, HWINEVENTHOOK,
};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetSaveFileNameW, OFN_EXPLORER, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW, OPEN_FILENAME_FLAGS,
};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, SetScrollPos, SetScrollRange, SetWindowTheme, BST_CHECKED, BST_UNCHECKED,
    DRAWITEMSTRUCT, INITCOMMONCONTROLSEX, INITCOMMONCONTROLSEX_ICC, MEASUREITEMSTRUCT,
    ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS,
    TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTS_ALWAYSTIP, TTTOOLINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    mouse_event, GetAsyncKeyState, GetLastInputInfo, RegisterHotKey, UnregisterHotKey,
    LASTINPUTINFO, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOUSEEVENTF_MOVE,
};
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS,
    RAWINPUTHEADER, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RID_INPUT,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW, Shell_NotifyIconW,
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, EnumWindows, FindWindowW, GetAncestor, GetCursorPos, GetDlgCtrlID,
    GetDlgItem, GetForegroundWindow, GetScrollPos, GetShellWindow, GetWindow, GetWindowRect,
    IsIconic, IsWindowVisible, IsZoomed, LoadCursorW, LoadIconW, LoadImageW, PostMessageW,
    RegisterClassW, RegisterWindowMessageW, SendMessageW, SetCursor, SetForegroundWindow,
    SetWindowPos, SetWindowsHookExW, ShowWindow, ShowWindowAsync, SystemParametersInfoW,
    TrackPopupMenu, UnhookWindowsHookEx, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_OWNERDRAW,
    BS_PUSHBUTTON, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, ES_CENTER, ES_NUMBER,
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GW_CHILD, GW_HWNDNEXT, HCURSOR,
    HHOOK, HICON, HTCLIENT, HWND_BROADCAST, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON,
    KBDLLHOOKSTRUCT, LR_LOADFROMFILE, MF_STRING, MINMAXINFO, MSLLHOOKSTRUCT, SB_LINEDOWN,
    SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT, SC_MONITORPOWER,
    SIZE_MINIMIZED, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPI_GETHIGHCONTRAST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TRACK_POPUP_MENU_FLAGS, WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOW_EX_STYLE, WINDOW_STYLE,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_DRAWITEM, WM_DWMCOMPOSITIONCHANGED, WM_ENABLE, WM_ERASEBKGND, WM_GETFONT,
    WM_GETMINMAXINFO, WM_HOTKEY, WM_INPUT, WM_INPUT_DEVICE_CHANGE, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MEASUREITEM, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_PRINTCLIENT, WM_RBUTTONUP, WM_SETFOCUS, WM_SETFONT,
    WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SIZE, WM_SYSCOMMAND, WM_THEMECHANGED, WM_TIMER, WM_USER,
    WM_VSCROLL, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

const APP_CLASS: PCWSTR = w!("OledSaverRustMain");
const OVERLAY_CLASS: PCWSTR = w!("OledSaverRustOverlay");
const APP_GUID: PCWSTR = w!("Local\\OLEDSaverRust-74A831E0-6D18-4FBE-B526-B817A32F9C01");
const WM_WAKE_BLACKOUT: u32 = WM_USER + 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_TRAY_EXIT: u32 = WM_APP + 2;
const WM_UPDATE_CHECKED: u32 = WM_APP + 3;
const WM_ACTIVITY_UPDATED: u32 = WM_APP + 4;
const WM_RESTACK_BLACKOUT: u32 = WM_APP + 5;
const TIMER_ID: usize = 1;
const CONTROLLER_TIMER_ID: usize = 2;
const FULLSCREEN_TIMER_ID: usize = 3;
const FULLSCREEN_DELAY: Duration = Duration::from_secs(60);
const CONTROLLER_POLL_IDLE_MS: u32 = 1_000;
const CONTROLLER_POLL_ACTIVE_MS: u32 = 50;
const CHILD_PAINT_SUBCLASS_ID: usize = 1;
const HOTKEY_ID: i32 = 9001;
const ID_BLACKOUT: usize = 1001;
const ID_PAUSE: usize = 1002;
const ID_RESET: usize = 1003;
const ID_SAVE: usize = 1004;
const ID_ACTION: usize = 1005;
const ID_TIMEOUT_EDIT: usize = 1006;
const ID_TITLE: usize = 1010;
const ID_SUBTITLE: usize = 1011;
const ID_COUNTDOWN: usize = 1012;
const ID_STATUS: usize = 1013;
const ID_TIMEOUT_LABEL: usize = 1014;
const ID_DISPLAY_LABEL: usize = 1016;
const ID_TIMEOUT_MINUS: usize = 1017;
const ID_TIMEOUT_PLUS: usize = 1018;
const ID_THEME_LABEL: usize = 1019;
const ID_THEME_COMBO: usize = 1020;
const ID_IDLE_LABEL: usize = 1021;
const ID_IDLE_COMBO: usize = 1022;
const ID_START_WITH_WINDOWS: usize = 1023;
const ID_MINIMIZE_TO_TRAY: usize = 1024;
const ID_HOTKEY_ENABLED: usize = 1025;
const ID_WAKE_SENSITIVITY_LABEL: usize = 1026;
const ID_WAKE_SENSITIVITY: usize = 1027;
const ID_DIAGNOSTICS: usize = 1028;
const ID_EXPORT_DIAGNOSTICS: usize = 1029;
const ID_UPDATE_TITLE: usize = 1030;
const ID_CHECK_UPDATES: usize = 1031;
const ID_UPDATE_STATUS: usize = 1032;
const ID_DOWNLOAD_UPDATE: usize = 1033;
const ID_DIAGNOSTICS_DESCRIPTION: usize = 1034;
const ID_TEAMS_DETECTION: usize = 1035;
const ID_MEDIA_DETECTION: usize = 1036;
const ID_PREFERENCES: usize = 1040;
const ID_ACTIVITY: usize = 1041;
const ID_PROTECTION_TITLE: usize = 1043;
const ID_TEAMS_STATUS_START: usize = 1045;
const ID_SELECT_DISPLAYS: usize = 1050;
const ID_CLEAR_DISPLAYS: usize = 1051;
const ID_REFRESH_DISPLAYS: usize = 1052;
const ID_ACTIVITY_STATUS: usize = 1053;
const ID_TIMEOUT_PRESETS: usize = 1054;
const ID_NOTIFICATION_BANNERS: usize = 1055;
const ID_MINIMIZE_FULLSCREEN: usize = 1056;
const ID_PRESET_START: usize = 1200;
const TEAMS_STATUS_OPTIONS: &[(&str, &str)] = &[
    ("InACall", "In a call"),
    ("Presenting", "Presenting"),
    ("Busy", "Busy"),
    ("DoNotDisturb", "Do not disturb"),
    ("Away", "Away"),
];
const ID_TRAY_OPEN: usize = 3001;
const ID_TRAY_BLACKOUT: usize = 3002;
const ID_TRAY_PAUSE: usize = 3003;
const ID_TRAY_EXIT: usize = 3004;
const ID_DISPLAY_START: usize = 1100;
const MAX_DISPLAY_CHECKBOXES: usize = 8;
const STARTUP_MESSAGE_NAME: PCWSTR = w!("OLEDSAVER_RUST_WM_SHOWME_RESTORE");
const KEYDOWN_MESSAGES: [u32; 2] = [0x0100, 0x0104];
const BUTTON_MESSAGES: [u32; 6] = [0x0201, 0x0204, 0x0207, 0x020B, 0x020E, 0x020A];
const LLKHF_INJECTED: u32 = 0x10;
const LLKHF_LOWER_IL_INJECTED: u32 = 0x02;
const LLMHF_INJECTED: u32 = 0x01;

static APP_WINDOW: AtomicIsize = AtomicIsize::new(0);
static SYSTEM_DARK: AtomicBool = AtomicBool::new(false);
static BLACKOUT_ACTIVE: AtomicBool = AtomicBool::new(false);
static BLACKOUT_RESTACK_PENDING: AtomicBool = AtomicBool::new(false);
static RAW_INPUT_ACTIVE: AtomicBool = AtomicBool::new(false);
static CONTROLLER_ACTIVE: AtomicBool = AtomicBool::new(false);
static CONTROLLER_CONNECTED_COUNT: AtomicI32 = AtomicI32::new(0);
static CONTROLLER_LAST_ACTIVITY: AtomicU32 = AtomicU32::new(0);
static CONTROLLER_HAS_ACTIVITY: AtomicBool = AtomicBool::new(false);
static LAST_KEY_TICK: AtomicU32 = AtomicU32::new(0);
static LAST_MOUSE_TICK: AtomicU32 = AtomicU32::new(0);
static MOUSE_X: AtomicI32 = AtomicI32::new(0);
static MOUSE_Y: AtomicI32 = AtomicI32::new(0);
static MOUSE_DX: AtomicI32 = AtomicI32::new(0);
static MOUSE_DY: AtomicI32 = AtomicI32::new(0);
static WAKE_SENSITIVITY: AtomicI32 = AtomicI32::new(10);
static BLACKOUT_START: AtomicU32 = AtomicU32::new(0);
static SHOW_APP_MESSAGE: AtomicU32 = AtomicU32::new(0);
static TASKBAR_CREATED_MESSAGE: AtomicU32 = AtomicU32::new(0);
static UPDATE_RESULT: OnceLock<Mutex<Option<UpdateCheckResult>>> = OnceLock::new();
static ACTIVITY_RESULT: OnceLock<Mutex<Option<ActivitySnapshot>>> = OnceLock::new();
static TEAMS_DETECTION_ENABLED: AtomicBool = AtomicBool::new(true);
static MEDIA_DETECTION_ENABLED: AtomicBool = AtomicBool::new(true);
static WATCHERS_STOP: AtomicBool = AtomicBool::new(false);
static WAKE_GUARD: OnceLock<Mutex<WakeGuard>> = OnceLock::new();
static OVERLAYS: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();
static KEYBOARD_HOOK: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
static ABSOLUTE_MOUSE_POSITIONS: OnceLock<Mutex<HashMap<isize, (i32, i32)>>> = OnceLock::new();
static mut APP_STATE: *mut AppState = null_mut();

struct AppState {
    ui_hwnd: HWND,
    hwnd: HWND,
    status: HWND,
    countdown: HWND,
    timeout: HWND,
    action: HWND,
    theme: HWND,
    idle_mode: HWND,
    start_with_windows: HWND,
    minimize_to_tray: HWND,
    hotkey_enabled: HWND,
    wake_sensitivity: HWND,
    diagnostics_enabled: HWND,
    teams_detection: HWND,
    media_detection: HWND,
    activity: ActivitySnapshot,
    update_status: HWND,
    download_update: HWND,
    update_busy: bool,
    update_url: Option<String>,
    scroll_offset: i32,
    tray_icon: HICON,
    tray_registered: bool,
    window_icon_large: HICON,
    window_icon_small: HICON,
    display_checks: Vec<DisplayCheckbox>,
    settings: AppSettings,
    paused: bool,
    last_wake: u32,
    session_activity: SessionActivity,
    was_visible_before_blackout: bool,
    pending_fullscreen: Option<PendingFullscreen>,
    minimized_fullscreen: Option<FullscreenWindow>,
    blackout_zorder_hooks: [HWINEVENTHOOK; 4],
    hidden_notification_banners: Vec<crate::notification_banners::HiddenBanner>,
    preferences_expanded: bool,
    activity_expanded: bool,
    fonts: UiFonts,
    tooltip_labels: Vec<Vec<u16>>,
}

#[derive(Clone, Copy)]
struct FullscreenWindow {
    hwnd: HWND,
    process_id: u32,
    thread_id: u32,
}

struct PendingFullscreen {
    window: FullscreenWindow,
    display_ids: Vec<String>,
    deadline: Instant,
}

#[derive(Default)]
struct UiFonts {
    body: HFONT,
    heading: HFONT,
    title: HFONT,
    countdown: HFONT,
    icon: HFONT,
}

impl Drop for UiFonts {
    fn drop(&mut self) {
        unsafe {
            for font in [
                self.body,
                self.heading,
                self.title,
                self.countdown,
                self.icon,
            ] {
                if !font.is_invalid() {
                    let _ = DeleteObject(font);
                }
            }
        }
    }
}

impl UiFonts {
    unsafe fn new(dpi: u32) -> Self {
        let make = |size: i32, weight: i32, face: PCWSTR| {
            CreateFontW(
                -scale_px(size, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32,
                face,
            )
        };
        Self {
            body: make(14, 400, w!("Segoe UI")),
            heading: make(15, 600, w!("Segoe UI")),
            title: make(26, 700, w!("Segoe UI")),
            countdown: make(44, 600, w!("Segoe UI")),
            icon: make(18, 400, w!("Segoe Fluent Icons")),
        }
    }
}

struct DisplayCheckbox {
    hwnd: HWND,
    id: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct UiSnapshot {
    pub settings: AppSettings,
    pub countdown: String,
    pub timeout_text: String,
    pub status: String,
    pub activity: String,
    pub update_status: String,
    pub paused: bool,
    pub controllers_connected: i32,
    pub controller_active: bool,
    pub dark: bool,
    pub high_contrast: Option<(u32, u32)>,
    pub updating: bool,
    pub downloadable: bool,
    pub displays: Vec<(i32, String, bool, bool)>,
    pub teams_statuses: Vec<(i32, String, bool, bool)>,
}

pub(crate) fn ui_snapshot() -> Option<UiSnapshot> {
    unsafe {
        let state = app_state_mut().as_ref()?;
        let text = |hwnd| {
            let mut buffer = [0u16; 2048];
            let length = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer)
                .max(0) as usize;
            String::from_utf16_lossy(&buffer[..length])
        };
        Some(UiSnapshot {
            settings: state.settings.clone(),
            countdown: text(state.countdown),
            timeout_text: text(state.timeout),
            status: text(state.status),
            activity: text(GetDlgItem(state.hwnd, ID_ACTIVITY_STATUS as i32).unwrap_or_default()),
            update_status: text(state.update_status),
            paused: state.paused,
            controllers_connected: CONTROLLER_CONNECTED_COUNT.load(Ordering::Acquire),
            controller_active: CONTROLLER_ACTIVE.load(Ordering::Acquire),
            dark: is_dark_theme(&state.settings.theme),
            high_contrast: high_contrast_colors(),
            updating: state.update_busy,
            downloadable: state.update_url.is_some(),
            displays: state
                .display_checks
                .iter()
                .enumerate()
                .map(|(index, display)| {
                    (
                        (ID_DISPLAY_START + index) as i32,
                        text(display.hwnd),
                        SendMessageW(display.hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1,
                        true,
                    )
                })
                .collect(),
            teams_statuses: TEAMS_STATUS_OPTIONS
                .iter()
                .enumerate()
                .map(|(index, (status, label))| {
                    (
                        (ID_TEAMS_STATUS_START + index) as i32,
                        (*label).to_owned(),
                        state
                            .settings
                            .teams_prevent_statuses
                            .iter()
                            .any(|value| value == status),
                        state.settings.teams_detection_enabled,
                    )
                })
                .collect(),
        })
    }
}

pub(crate) fn ui_command(id: i32, value: i32, text: &str) {
    unsafe {
        let Some(state) = app_state_mut().as_ref() else {
            return;
        };
        let hwnd = state.hwnd;
        if id as usize == ID_TIMEOUT_EDIT {
            set_text(state.timeout, text);
            return;
        }
        if matches!(id as usize, ID_SAVE | ID_TIMEOUT_MINUS | ID_TIMEOUT_PLUS) {
            set_text(state.timeout, text);
        }
        let combo = is_combo_id(id as usize);
        if let Ok(control) = GetDlgItem(hwnd, id) {
            if combo {
                let _ = SendMessageW(control, 0x014e, WPARAM(value.max(0) as usize), LPARAM(0));
            } else if is_checkbox_id(id as usize)
                || (ID_DISPLAY_START..ID_DISPLAY_START + MAX_DISPLAY_CHECKBOXES)
                    .contains(&(id as usize))
                || (ID_TEAMS_STATUS_START..ID_TEAMS_STATUS_START + TEAMS_STATUS_OPTIONS.len())
                    .contains(&(id as usize))
            {
                let _ = SendMessageW(
                    control,
                    BM_SETCHECK,
                    WPARAM(usize::from(value != 0)),
                    LPARAM(0),
                );
            }
        }
        let notification = if combo { 1 << 16 } else { 0 };
        let _ = SendMessageW(
            hwnd,
            WM_COMMAND,
            WPARAM(id as usize | notification),
            LPARAM(
                if matches!(
                    id as usize,
                    ID_NOTIFICATION_BANNERS | ID_MINIMIZE_FULLSCREEN
                ) {
                    value as isize
                } else {
                    0
                },
            ),
        );
        update_countdown();
    }
}

pub(crate) fn ui_close() {
    unsafe {
        if let Some(state) = app_state_mut().as_ref() {
            let _ = PostMessageW(state.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub(crate) fn ui_minimize_to_tray() -> bool {
    unsafe {
        app_state_mut()
            .as_ref()
            .is_some_and(|state| state.settings.minimize_to_tray_on_close && state.tray_registered)
    }
}

pub(crate) fn configure_ui_window(hwnd: HWND) {
    let mut focus = false;
    unsafe {
        if let Some(state) = app_state_mut().as_mut() {
            focus = state.ui_hwnd != hwnd;
            state.ui_hwnd = hwnd;
            if let Err(error) = update_app_icons(state) {
                set_text(
                    state.status,
                    &format!("Could not refresh application icons: {error}"),
                );
            }
        }
    }
    let handle = hwnd.0 as isize;
    // A lazily created frontend may not have an HWND until its first native event.
    let _ = slint::invoke_from_event_loop(move || unsafe {
        let hwnd = HWND(handle as *mut c_void);
        if app_state_mut()
            .as_ref()
            .is_some_and(|state| state.ui_hwnd == hwnd)
        {
            if !IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                fit_window_to_work_area(hwnd);
            }
            if focus && IsWindowVisible(hwnd).as_bool() {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    });
}

pub(crate) fn ui_window_released() {
    unsafe {
        if let Some(state) = app_state_mut().as_mut() {
            state.ui_hwnd = HWND::default();
        }
    }
}

pub(crate) fn reclaim_ui_working_set() {
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

struct OwnedIcon(HICON);

struct SavedControlDc(HDC, i32);

impl SavedControlDc {
    unsafe fn new(dc: HDC) -> Self {
        Self(dc, SaveDC(dc))
    }
}

impl Drop for SavedControlDc {
    fn drop(&mut self) {
        if self.1 != 0 {
            unsafe {
                let _ = RestoreDC(self.0, self.1);
            }
        }
    }
}

impl OwnedIcon {
    fn into_inner(mut self) -> HICON {
        std::mem::replace(&mut self.0, HICON::default())
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

fn load_app_icon(dpi: u32, base_size: u32) -> windows::core::Result<OwnedIcon> {
    let path = std::env::current_exe()
        .map_err(|error| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                format!("Could not locate the application icon: {error}"),
            )
        })?
        .with_file_name("app.ico");
    let path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let size = ((base_size * dpi.max(96) + 48) / 96).max(1) as i32;
    let icon = unsafe {
        LoadImageW(
            HINSTANCE::default(),
            PCWSTR(path.as_ptr()),
            IMAGE_ICON,
            size,
            size,
            LR_LOADFROMFILE,
        )?
    };
    Ok(OwnedIcon(HICON(icon.0)))
}

fn high_contrast_colors() -> Option<(u32, u32)> {
    if high_contrast_enabled() {
        unsafe {
            Some((
                colorref_to_argb(GetSysColor(COLOR_WINDOW)),
                colorref_to_argb(GetSysColor(COLOR_WINDOWTEXT)),
            ))
        }
    } else {
        None
    }
}

fn colorref_to_argb(color: u32) -> u32 {
    0xff00_0000 | ((color & 0xff) << 16) | (color & 0x00ff_00) | ((color >> 16) & 0xff)
}

fn update_startup_registration(enabled: bool) -> windows::core::Result<()> {
    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const VALUE_NAME: PCWSTR = w!("OLEDSaverRust");

    let command = if enabled {
        let executable = std::env::current_exe()
            .map_err(|error| registry_error(error.raw_os_error().unwrap_or(1) as u32))?
            .to_string_lossy()
            .into_owned();
        Some(wide(&format!("\"{executable}\" --minimized")))
    } else {
        None
    };

    unsafe {
        let mut key = HKEY::default();
        let status = if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key)
        };
        if status.0 == 2 && !enabled {
            return Ok(());
        }
        if status.0 != 0 {
            return Err(registry_error(status.0));
        }

        let result = if let Some(command) = command {
            let bytes = std::slice::from_raw_parts(
                command.as_ptr().cast::<u8>(),
                command.len() * size_of::<u16>(),
            );
            let status = RegSetValueExW(key, VALUE_NAME, 0, REG_SZ, Some(bytes));
            if status.0 == 0 {
                Ok(())
            } else {
                Err(registry_error(status.0))
            }
        } else {
            let status = RegDeleteValueW(key, VALUE_NAME);
            if status.0 == 0 || status.0 == 2 {
                Ok(())
            } else {
                Err(registry_error(status.0))
            }
        };
        let _ = RegCloseKey(key);
        result
    }
}

fn registry_error(code: u32) -> windows::core::Error {
    windows::core::Error::new(
        windows::core::HRESULT((0x80070000u32 | code) as i32),
        format!("Windows registry error {code}"),
    )
}

unsafe fn register_tray_icon(state: &mut AppState) -> windows::core::Result<()> {
    let icon =
        load_app_icon(windows::Win32::UI::HiDpi::GetDpiForWindow(state.hwnd), 16)?.into_inner();
    let data = tray_icon_data(state.hwnd, icon);
    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        let _ = DestroyIcon(icon);
        return Err(windows::core::Error::from_win32());
    }
    if !state.tray_icon.is_invalid() {
        let _ = DestroyIcon(state.tray_icon);
    }
    state.tray_icon = icon;
    state.tray_registered = true;
    Ok(())
}

unsafe fn unregister_tray_icon(state: &mut AppState) {
    if state.tray_registered && !state.tray_icon.is_invalid() {
        let data = tray_icon_data(state.hwnd, state.tray_icon);
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
    state.tray_registered = false;
    if !state.tray_icon.is_invalid() {
        let _ = DestroyIcon(state.tray_icon);
        state.tray_icon = HICON::default();
    }
}

unsafe fn update_app_icons(state: &mut AppState) -> windows::core::Result<()> {
    let target = if state.ui_hwnd.is_invalid() {
        state.hwnd
    } else {
        state.ui_hwnd
    };
    let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(target).max(96);
    let large = load_app_icon(dpi, 32)?;
    let small = load_app_icon(dpi, 16)?;
    let tray = if state.tray_registered {
        Some(load_app_icon(dpi, 16)?)
    } else {
        None
    };
    if let Some(icon) = tray.as_ref() {
        let data = tray_icon_data(state.hwnd, icon.0);
        if !Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
            return Err(windows::core::Error::from_win32());
        }
    }

    let old_large = std::mem::replace(&mut state.window_icon_large, large.into_inner());
    let old_small = std::mem::replace(&mut state.window_icon_small, small.into_inner());
    for window in [state.hwnd, state.ui_hwnd]
        .into_iter()
        .filter(|hwnd| !hwnd.is_invalid())
    {
        let _ = SendMessageW(
            window,
            0x0080,
            WPARAM(1),
            LPARAM(state.window_icon_large.0 as isize),
        );
        let _ = SendMessageW(
            window,
            0x0080,
            WPARAM(0),
            LPARAM(state.window_icon_small.0 as isize),
        );
    }
    if let Some(icon) = tray {
        let old_tray = std::mem::replace(&mut state.tray_icon, icon.into_inner());
        if !old_tray.is_invalid() {
            let _ = DestroyIcon(old_tray);
        }
    }
    let _ = DestroyIcon(old_large);
    let _ = DestroyIcon(old_small);
    Ok(())
}

fn tray_icon_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS(
            NIF_ICON.0 | NIF_MESSAGE.0 | NIF_TIP.0 | NIF_SHOWTIP.0,
        ),
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon,
        ..Default::default()
    };
    let tip = wide("OLED Saver (Rust) - Active");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    data
}

fn log_diagnostic_context(state: &AppState) {
    if !diagnostics::is_enabled() {
        return;
    }
    diagnostics::write(
        "session.settings",
        &format!(
            "timeout_minutes={} idle_mode={} action={} sensitivity={} controllers={}",
            state.settings.timeout_minutes,
            state.settings.idle_mode,
            state.settings.screen_action,
            state.settings.wake_sensitivity_pixels,
            CONTROLLER_CONNECTED_COUNT.load(Ordering::Acquire)
        ),
    );
    for (device, bounds) in get_connected_monitors() {
        diagnostics::write(
            "session.display",
            &format!(
                "display={device} bounds={},{} {}x{}",
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height()
            ),
        );
    }
}

type UpdateCheckResult = Result<Option<(String, String)>, String>;

struct WinHttpHandle(*mut c_void);

impl WinHttpHandle {
    fn new(handle: *mut c_void) -> windows::core::Result<Self> {
        if handle.is_null() {
            Err(windows::core::Error::from_win32())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

unsafe fn fetch_latest_release_json() -> Result<String, String> {
    let api_path = wide(&format!(
        "/repos/{}/releases/latest",
        oled_saver::update::REPOSITORY
    ));
    let user_agent = wide(&format!("OLEDSaver/{}", env!("CARGO_PKG_VERSION")));
    let session = WinHttpHandle::new(WinHttpOpen(
        PCWSTR(user_agent.as_ptr()),
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        PCWSTR::null(),
        PCWSTR::null(),
        0,
    ))
    .map_err(|error| error.to_string())?;
    WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000)
        .map_err(|error| error.to_string())?;
    let connection = WinHttpHandle::new(WinHttpConnect(session.0, w!("api.github.com"), 443, 0))
        .map_err(|error| error.to_string())?;
    let request = WinHttpHandle::new(WinHttpOpenRequest(
        connection.0,
        w!("GET"),
        PCWSTR(api_path.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        null_mut(),
        WINHTTP_FLAG_SECURE,
    ))
    .map_err(|error| error.to_string())?;
    // WinHTTP receives a counted header slice, not a NUL-terminated string.
    let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n"
        .encode_utf16()
        .collect();
    WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)
        .map_err(|error| error.to_string())?;
    WinHttpReceiveResponse(request.0, null_mut()).map_err(|error| error.to_string())?;

    let mut status_code = 0u32;
    let mut status_length = size_of::<u32>() as u32;
    WinHttpQueryHeaders(
        request.0,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        PCWSTR::null(),
        Some((&mut status_code as *mut u32).cast()),
        &mut status_length,
        null_mut(),
    )
    .map_err(|error| error.to_string())?;
    if status_code != 200 {
        return Err(format!("GitHub returned HTTP status {status_code}."));
    }

    const RESPONSE_LIMIT: usize = 2 * 1024 * 1024;
    let mut response = Vec::new();
    loop {
        let mut available = 0u32;
        WinHttpQueryDataAvailable(request.0, &mut available).map_err(|error| error.to_string())?;
        if available == 0 {
            break;
        }
        let next_len = response.len().saturating_add(available as usize);
        if next_len > RESPONSE_LIMIT {
            return Err("GitHub update response exceeded the size limit.".into());
        }
        let start = response.len();
        response.resize(next_len, 0);
        let mut read = 0u32;
        if let Err(error) = WinHttpReadData(
            request.0,
            response[start..].as_mut_ptr().cast(),
            available,
            &mut read,
        ) {
            response.truncate(start);
            return Err(error.to_string());
        }
        response.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }
    String::from_utf8(response).map_err(|error| format!("GitHub returned invalid UTF-8: {error}"))
}

fn check_latest_update() -> UpdateCheckResult {
    let json = unsafe { fetch_latest_release_json() }?;
    parse_latest_release(&json, env!("CARGO_PKG_VERSION"))
}

unsafe fn begin_update_check(hwnd: HWND, state: &mut AppState) {
    if state.update_busy {
        return;
    }
    state.update_busy = true;
    state.update_url = None;
    let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
        GetDlgItem(hwnd, ID_CHECK_UPDATES as i32).unwrap_or_default(),
        BOOL(0),
    );
    let _ =
        windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(state.download_update, BOOL(0));
    set_text(
        state.update_status,
        "Checking the latest stable GitHub release...",
    );
    let window_handle = hwnd.0 as isize;
    std::thread::spawn(move || {
        let result = check_latest_update();
        let shared = UPDATE_RESULT.get_or_init(|| Mutex::new(None));
        *shared.lock().unwrap() = Some(result);
        let target = HWND(window_handle as *mut c_void);
        if PostMessageW(target, WM_UPDATE_CHECKED, WPARAM(0), LPARAM(0)).is_err() {
            shared.lock().unwrap().take();
        }
    });
}

unsafe fn start_activity_watchers(hwnd: HWND) {
    WATCHERS_STOP.store(false, Ordering::Release);
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        let com_status = CoInitializeEx(None, COINIT_MULTITHREADED);
        if com_status.is_err() {
            diagnostics::write(
                "watchers.com_initialization_failed",
                &format!("HRESULT {:#010x}", com_status.0 as u32),
            );
            return;
        }
        let mut media_tracker = MediaTracker::default();
        let mut previous = ActivitySnapshot::default();
        loop {
            if WATCHERS_STOP.load(Ordering::Acquire) || APP_WINDOW.load(Ordering::Acquire) != hwnd {
                break;
            }
            let teams_enabled = TEAMS_DETECTION_ENABLED.load(Ordering::Acquire);
            let media_enabled = MEDIA_DETECTION_ENABLED.load(Ordering::Acquire);
            let current = watchers::poll_activity(&mut media_tracker, teams_enabled, media_enabled);
            if current != previous {
                if let Some(mut shared) =
                    ACTIVITY_RESULT.get_or_init(|| Mutex::new(None)).lock().ok()
                {
                    *shared = Some(current.clone());
                }
                if PostMessageW(
                    HWND(hwnd as *mut c_void),
                    WM_ACTIVITY_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                )
                .is_err()
                {
                    break;
                }
                previous = current;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        CoUninitialize();
    });
}

unsafe fn open_update_download(hwnd: HWND, state: &mut AppState) {
    let Some(url) = state.update_url.as_deref() else {
        return;
    };
    let url = wide(url);
    let result = ShellExecuteW(
        hwnd,
        w!("open"),
        PCWSTR(url.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
    if result.0 as isize <= 32 {
        set_text(
            state.update_status,
            "Could not open the verified download URL.",
        );
    } else {
        set_text(
            state.update_status,
            "Download opened in your browser. Replace the EXE after exiting; settings are kept.",
        );
    }
}

unsafe fn export_diagnostics(hwnd: HWND, state: &mut AppState) {
    let filter = wide("Text files (*.txt)\0*.txt\0All files (*.*)\0*.*\0");
    let title = wide("Save OLED Saver Diagnostic Log");
    let default_extension = wide("txt");
    let mut filename = wide("OLEDSaver-diagnostics.txt");
    filename.resize(1024, 0);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(filename.as_mut_ptr()),
        nMaxFile: filename.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(default_extension.as_ptr()),
        Flags: OPEN_FILENAME_FLAGS(OFN_EXPLORER.0 | OFN_OVERWRITEPROMPT.0 | OFN_PATHMUSTEXIST.0),
        ..Default::default()
    };
    if !GetSaveFileNameW(&mut dialog).as_bool() {
        let error = CommDlgExtendedError();
        if error.0 != 0 {
            set_text(
                state.status,
                &format!("Could not open export dialog (error {:#x}).", error.0),
            );
        }
        return;
    }

    let end = filename
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(filename.len());
    let destination = std::path::PathBuf::from(String::from_utf16_lossy(&filename[..end]));
    match diagnostics::export(&destination) {
        Ok(()) => set_text(state.status, "Diagnostic log exported successfully."),
        Err(error) => set_text(
            state.status,
            &format!("Could not export diagnostic log: {error}"),
        ),
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let menu = match CreatePopupMenu() {
        Ok(menu) => menu,
        Err(error) => {
            if let Some(state) = app_state_mut().as_mut() {
                set_text(state.status, &format!("Could not open tray menu: {error}"));
            }
            return;
        }
    };
    let Some(state) = app_state_mut().as_ref() else {
        let _ = DestroyMenu(menu);
        return;
    };
    let pause_text = if state.paused {
        w!("Resume Timer")
    } else {
        w!("Pause Timer")
    };
    let result = (|| -> windows::core::Result<()> {
        AppendMenuW(menu, MF_STRING, ID_TRAY_OPEN, w!("Open OLED Saver"))?;
        AppendMenuW(menu, MF_STRING, ID_TRAY_BLACKOUT, w!("Blackout Now"))?;
        AppendMenuW(menu, MF_STRING, ID_TRAY_PAUSE, pause_text)?;
        AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, w!("Exit OLED Saver"))?;
        let mut point = windows::Win32::Foundation::POINT::default();
        GetCursorPos(&mut point)?;
        let _ = SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TRACK_POPUP_MENU_FLAGS(TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0),
            point.x,
            point.y,
            0,
            hwnd,
            None,
        )
        .0;
        if selected > 0 {
            let _ = SendMessageW(hwnd, WM_COMMAND, WPARAM(selected as usize), LPARAM(0));
        }
        Ok(())
    })();
    let _ = DestroyMenu(menu);
    if let Err(error) = result {
        if let Some(state) = app_state_mut().as_mut() {
            set_text(state.status, &format!("Could not open tray menu: {error}"));
        }
    }
}

unsafe fn restore_from_tray(_hwnd: HWND) {
    crate::slint_ui::show();
}

struct MutexHandle(HANDLE);

impl Drop for MutexHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

pub fn show_startup_error(message: &str) {
    let text = wide(message);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("OLED Saver"),
            windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR
                | windows::Win32::UI::WindowsAndMessaging::MB_OK,
        );
    }
}

pub fn run() -> windows::core::Result<()> {
    let app_id = w!("OLEDSaver.Rust");
    unsafe {
        windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(app_id)?;
    }
    let start_minimized = std::env::args().any(|argument| {
        argument.eq_ignore_ascii_case("--minimized") || argument.eq_ignore_ascii_case("-minimized")
    });
    let instance = unsafe { GetModuleHandleW(None)? };
    let mutex = unsafe { CreateMutexW(None, true, APP_GUID)? };
    let _mutex = MutexHandle(mutex);
    if unsafe { windows::Win32::Foundation::GetLastError() }
        == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
    {
        if !start_minimized {
            restore_existing_window();
        }
        return Ok(());
    }
    crate::taskbar::restore();
    SHOW_APP_MESSAGE.store(
        unsafe { RegisterWindowMessageW(STARTUP_MESSAGE_NAME) },
        Ordering::Release,
    );
    TASKBAR_CREATED_MESSAGE.store(
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        Ordering::Release,
    );

    let mut settings = AppSettings::load().map_err(|error| {
        windows::core::Error::new(
            windows::core::HRESULT(
                (0x80070000u32 | error.raw_os_error().unwrap_or(1) as u32) as i32,
            ),
            format!("Could not load OLED Saver settings: {error}"),
        )
    })?;
    settings.acrylic_enabled = false;
    diagnostics::set_enabled(settings.diagnostics_enabled);
    diagnostics::write(
        "session.settings",
        &format!(
            "timeout_minutes={} idle_mode={} action={} sensitivity={}",
            settings.timeout_minutes,
            settings.idle_mode,
            settings.screen_action,
            settings.wake_sensitivity_pixels
        ),
    );
    let _gdiplus = GdiPlusSession::start()?;
    unsafe {
        let common_controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: INITCOMMONCONTROLSEX_ICC(4),
        };
        if !InitCommonControlsEx(&common_controls).as_bool() {
            return Err(windows::core::Error::from_win32());
        }
        register_window_classes(instance.into())?;
        let dpi = windows::Win32::UI::HiDpi::GetDpiForSystem();
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            APP_CLASS,
            w!("OLED Saver (Rust)"),
            WS_OVERLAPPEDWINDOW | WS_VSCROLL | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale_px(780, dpi),
            scale_px(820, dpi),
            None,
            None,
            instance,
            None,
        )?;
        fit_window_to_work_area(hwnd);
        let window_dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96);
        let window_icon_large = load_app_icon(window_dpi, 32)?;
        let window_icon_small = load_app_icon(window_dpi, 16)?;
        let _ = SendMessageW(
            hwnd,
            0x0080,
            WPARAM(1),
            LPARAM(window_icon_large.0 .0 as isize),
        );
        let _ = SendMessageW(
            hwnd,
            0x0080,
            WPARAM(0),
            LPARAM(window_icon_small.0 .0 as isize),
        );
        let state = Box::new(AppState {
            ui_hwnd: HWND::default(),
            hwnd,
            status: HWND::default(),
            countdown: HWND::default(),
            timeout: HWND::default(),
            action: HWND::default(),
            theme: HWND::default(),
            idle_mode: HWND::default(),
            start_with_windows: HWND::default(),
            minimize_to_tray: HWND::default(),
            hotkey_enabled: HWND::default(),
            wake_sensitivity: HWND::default(),
            diagnostics_enabled: HWND::default(),
            teams_detection: HWND::default(),
            media_detection: HWND::default(),
            activity: ActivitySnapshot::default(),
            update_status: HWND::default(),
            download_update: HWND::default(),
            update_busy: false,
            update_url: None,
            scroll_offset: 0,
            tray_icon: HICON::default(),
            tray_registered: false,
            window_icon_large: window_icon_large.into_inner(),
            window_icon_small: window_icon_small.into_inner(),
            display_checks: Vec::new(),
            settings,
            paused: false,
            last_wake: 0,
            session_activity: SessionActivity::default(),
            was_visible_before_blackout: false,
            pending_fullscreen: None,
            minimized_fullscreen: None,
            blackout_zorder_hooks: [HWINEVENTHOOK::default(); 4],
            hidden_notification_banners: Vec::new(),
            preferences_expanded: false,
            activity_expanded: false,
            fonts: UiFonts::new(window_dpi),
            tooltip_labels: Vec::new(),
        });
        WAKE_GUARD.get_or_init(|| Mutex::new(WakeGuard::default()));
        OVERLAYS.get_or_init(|| Mutex::new(Vec::new()));
        WAKE_SENSITIVITY.store(
            state.settings.wake_sensitivity_pixels as i32,
            Ordering::Release,
        );
        TEAMS_DETECTION_ENABLED.store(state.settings.teams_detection_enabled, Ordering::Release);
        MEDIA_DETECTION_ENABLED.store(
            state.settings.media_playback_detection_enabled,
            Ordering::Release,
        );
        APP_STATE = Box::into_raw(state);
        APP_WINDOW.store(hwnd.0 as isize, Ordering::Release);
        create_controls(hwnd, instance.into());
        refresh_display_controls(&mut *APP_STATE, instance.into());
        create_modern_controls(hwnd, instance.into());
        sync_display_checkbox_states(&*APP_STATE);
        update_activity_summary(&*APP_STATE);
        install_action_tooltips(hwnd, instance.into());
        apply_control_fonts(hwnd, &(*APP_STATE).fonts);
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
        update_scrollbar(hwnd, dpi, 0);
        layout_controls(hwnd, dpi, 0);
        let state = &mut *APP_STATE;
        log_diagnostic_context(state);
        let register_startup = state.settings.start_with_windows;
        if register_startup {
            if let Err(error) = update_startup_registration(true) {
                set_text(
                    state.status,
                    &format!("Could not update Windows startup entry: {error}"),
                );
            }
        }
        if let Err(error) = register_tray_icon(state) {
            set_text(
                state.status,
                &format!("System tray icon unavailable: {error}"),
            );
        }
        let tick = now_tick();
        LAST_KEY_TICK.store(tick, Ordering::Release);
        LAST_MOUSE_TICK.store(tick, Ordering::Release);
        if !register_raw_input(hwnd) {
            install_input_hooks(instance.into())?;
            set_text(
                state.status,
                "Raw input registration failed; using system-hook fallback.",
            );
        }
        start_activity_watchers(hwnd);
        if state.settings.hotkey_enabled {
            if RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x42).is_err() {
                set_text(state.status, "Could not register Ctrl+Alt+Shift+B hotkey.");
            }
        }
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(hwnd, TIMER_ID, 1_000, None);
        poll_controllers();
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(
            hwnd,
            CONTROLLER_TIMER_ID,
            controller_poll_interval_ms(),
            None,
        );
        update_countdown();
        let result = crate::slint_ui::run(start_minimized);
        if windows::Win32::UI::WindowsAndMessaging::IsWindow(hwnd).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        cleanup();
        return result.map_err(|error| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                error.to_string(),
            )
        });
    }
}

unsafe fn register_window_classes(instance: HINSTANCE) -> windows::core::Result<()> {
    let cursor = LoadCursorW(None, IDC_ARROW)?;
    let icon = LoadIconW(None, IDI_APPLICATION)?;
    let main_class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(main_window_proc),
        hInstance: instance,
        hCursor: cursor,
        hIcon: icon,
        lpszClassName: APP_CLASS,
        ..Default::default()
    };
    if RegisterClassW(&main_class) == 0 {
        return Err(windows::core::Error::from_win32());
    }

    let overlay_background = windows::Win32::Graphics::Gdi::HBRUSH(
        GetStockObject(windows::Win32::Graphics::Gdi::BLACK_BRUSH).0,
    );
    let overlay_class = WNDCLASSW {
        lpfnWndProc: Some(overlay_window_proc),
        hInstance: instance,
        hbrBackground: overlay_background,
        lpszClassName: OVERLAY_CLASS,
        ..Default::default()
    };
    if RegisterClassW(&overlay_class) == 0 {
        return Err(windows::core::Error::from_win32());
    }
    Ok(())
}

unsafe fn create_controls(hwnd: HWND, instance: HINSTANCE) {
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("OLED Blackout Saver"),
        WS_CHILD | WS_VISIBLE,
        24,
        20,
        500,
        36,
        ID_TITLE,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Protect OLED displays after inactivity"),
        WS_CHILD | WS_VISIBLE,
        26,
        58,
        600,
        26,
        ID_SUBTITLE,
    );
    let state = &mut *APP_STATE;
    state.countdown = create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("05:00"),
        WS_CHILD | WS_VISIBLE,
        28,
        120,
        300,
        58,
        ID_COUNTDOWN,
    );
    state.status = create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("ACTIVE"),
        WS_CHILD | WS_VISIBLE,
        30,
        185,
        600,
        28,
        ID_STATUS,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Timeout (minutes, 1–180)"),
        WS_CHILD | WS_VISIBLE,
        30,
        250,
        280,
        25,
        ID_TIMEOUT_LABEL,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Idle detection"),
        WS_CHILD | WS_VISIBLE,
        300,
        250,
        220,
        25,
        ID_IDLE_LABEL,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Displays to protect (OLED overlay)"),
        WS_CHILD | WS_VISIBLE,
        30,
        506,
        450,
        22,
        ID_DISPLAY_LABEL,
    );
    let timeout_text = wide(&state.settings.timeout_minutes.to_string());
    state.timeout = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("EDIT"),
        PCWSTR(timeout_text.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE((ES_NUMBER | ES_CENTER) as u32),
        30,
        282,
        90,
        32,
        hwnd,
        child_id(ID_TIMEOUT_EDIT),
        instance,
        None,
    )
    .unwrap_or_default();
    install_child_paint_subclass(state.timeout, hwnd);
    state.idle_mode = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("COMBOBOX"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0213),
        300,
        282,
        240,
        100,
        hwnd,
        child_id(ID_IDLE_COMBO),
        instance,
        None,
    )
    .unwrap_or_default();
    install_child_paint_subclass(state.idle_mode, hwnd);
    for mode in ["Keyboard only", "Keyboard + mouse"] {
        let text = wide(mode);
        let _ = SendMessageW(
            state.idle_mode,
            0x0143,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
        );
    }
    let _ = SendMessageW(
        state.idle_mode,
        0x014e,
        WPARAM(usize::from(state.settings.idle_mode == "KeyboardAndMouse")),
        LPARAM(0),
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("−"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        130,
        282,
        36,
        32,
        ID_TIMEOUT_MINUS,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("+"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        172,
        282,
        36,
        32,
        ID_TIMEOUT_PLUS,
    );
    state.action = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Action: OLED blackout overlay"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        30,
        330,
        360,
        38,
        ID_ACTION,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Theme"),
        WS_CHILD | WS_VISIBLE,
        30,
        780,
        90,
        22,
        ID_THEME_LABEL,
    );
    state.theme = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("COMBOBOX"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0213),
        120,
        776,
        130,
        100,
        hwnd,
        child_id(ID_THEME_COMBO),
        instance,
        None,
    )
    .unwrap_or_default();
    install_child_paint_subclass(state.theme, hwnd);
    for theme in ["System", "Light", "Dark"] {
        let text = wide(theme);
        let _ = SendMessageW(
            state.theme,
            0x0143,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
        );
    }
    let theme_index = match state.settings.theme.as_str() {
        "Light" => 1,
        "Dark" => 2,
        _ => 0,
    };
    let _ = SendMessageW(state.theme, 0x014e, WPARAM(theme_index), LPARAM(0));
    state.start_with_windows = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Start with Windows"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        30,
        858,
        230,
        24,
        ID_START_WITH_WINDOWS,
    );
    state.minimize_to_tray = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Close to system tray"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        300,
        858,
        250,
        24,
        ID_MINIMIZE_TO_TRAY,
    );
    let _ = SendMessageW(
        state.start_with_windows,
        BM_SETCHECK,
        WPARAM(if state.settings.start_with_windows {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    let _ = SendMessageW(
        state.minimize_to_tray,
        BM_SETCHECK,
        WPARAM(if state.settings.minimize_to_tray_on_close {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    state.hotkey_enabled = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Ctrl+Alt+Shift+B hotkey"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        530,
        858,
        155,
        24,
        ID_HOTKEY_ENABLED,
    );
    let _ = SendMessageW(
        state.hotkey_enabled,
        BM_SETCHECK,
        WPARAM(if state.settings.hotkey_enabled {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Mouse wake sensitivity"),
        WS_CHILD | WS_VISIBLE,
        30,
        900,
        200,
        24,
        ID_WAKE_SENSITIVITY_LABEL,
    );
    state.wake_sensitivity = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("COMBOBOX"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0213),
        230,
        896,
        280,
        100,
        hwnd,
        child_id(ID_WAKE_SENSITIVITY),
        instance,
        None,
    )
    .unwrap_or_default();
    install_child_paint_subclass(state.wake_sensitivity, hwnd);
    for option in ["Sensitive (4 px)", "Normal (10 px)", "Firm (25 px)"] {
        let text = wide(option);
        let _ = SendMessageW(
            state.wake_sensitivity,
            0x0143,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
        );
    }
    let sensitivity_index = if state.settings.wake_sensitivity_pixels <= 5 {
        0
    } else if state.settings.wake_sensitivity_pixels >= 20 {
        2
    } else {
        1
    };
    let _ = SendMessageW(
        state.wake_sensitivity,
        0x014e,
        WPARAM(sensitivity_index),
        LPARAM(0),
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Updates and diagnostics"),
        WS_CHILD | WS_VISIBLE,
        30,
        978,
        450,
        24,
        ID_UPDATE_TITLE,
    );
    state.teams_detection = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Pause during Teams calls, presenting, or busy"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        30,
        1008,
        420,
        24,
        ID_TEAMS_DETECTION,
    );
    let _ = SendMessageW(
        state.teams_detection,
        BM_SETCHECK,
        WPARAM(if state.settings.teams_detection_enabled {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    state.media_detection = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Pause during recognized media playback"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        30,
        1036,
        420,
        24,
        ID_MEDIA_DETECTION,
    );
    let _ = SendMessageW(
        state.media_detection,
        BM_SETCHECK,
        WPARAM(if state.settings.media_playback_detection_enabled {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    state.diagnostics_enabled = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Enable diagnostic logging"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        30,
        1066,
        340,
        24,
        ID_DIAGNOSTICS,
    );
    let _ = SendMessageW(
        state.diagnostics_enabled,
        BM_SETCHECK,
        WPARAM(if state.settings.diagnostics_enabled {
            BST_CHECKED.0 as usize
        } else {
            BST_UNCHECKED.0 as usize
        }),
        LPARAM(0),
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Export diagnostic log..."),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        390,
        1064,
        230,
        36,
        ID_EXPORT_DIAGNOSTICS,
    );
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Logs are local and size-limited; they exclude typed text, key codes, window titles, and uploads."),
        WS_CHILD | WS_VISIBLE,
        30,
        1100,
        620,
        40,
        ID_DIAGNOSTICS_DESCRIPTION,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Check for updates"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        30,
        1150,
        190,
        38,
        ID_CHECK_UPDATES,
    );
    state.download_update = create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Open download"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        235,
        1150,
        180,
        38,
        ID_DOWNLOAD_UPDATE,
    );
    let _ =
        windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(state.download_update, BOOL(0));
    let update_status_text = wide(&format!(
        "Installed v{}. Checks official stable releases.",
        env!("CARGO_PKG_VERSION")
    ));
    state.update_status = create_control(
        hwnd,
        instance,
        w!("STATIC"),
        PCWSTR(update_status_text.as_ptr()),
        WS_CHILD | WS_VISIBLE,
        30,
        1198,
        620,
        42,
        ID_UPDATE_STATUS,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Blackout Now (Ctrl+Alt+Shift+B)"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        30,
        390,
        250,
        44,
        ID_BLACKOUT,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Pause Timer"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        300,
        390,
        180,
        44,
        ID_PAUSE,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Reset Timer"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        30,
        450,
        180,
        40,
        ID_RESET,
    );
    create_control(
        hwnd,
        instance,
        w!("BUTTON"),
        w!("Save Settings"),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        30,
        510,
        180,
        40,
        ID_SAVE,
    );
    let action_text = if state.settings.screen_action == "HardwarePowerOff" {
        "Turn Off Screens Now"
    } else {
        "Blackout Now (Ctrl+Alt+Shift+B)"
    };
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
        GetDlgItem(hwnd, ID_BLACKOUT as i32).unwrap_or_default(),
        PCWSTR(wide(action_text).as_ptr()),
    );
}

unsafe fn refresh_window_appearance(state: &mut AppState) {
    let mut light = 1u32;
    let mut bytes = size_of::<u32>() as u32;
    let _ = RegGetValueW(
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
        RRF_RT_REG_DWORD,
        None,
        Some((&mut light as *mut u32).cast()),
        Some(&mut bytes),
    );
    SYSTEM_DARK.store(light == 0, Ordering::Relaxed);
    let high_contrast = high_contrast_enabled();
    let dark = is_dark_theme(&state.settings.theme);
    let dark_mode = i32::from(dark && !high_contrast);
    let _ = DwmSetWindowAttribute(
        state.hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        (&dark_mode as *const i32).cast(),
        size_of::<i32>() as u32,
    );

    renderer::clear_cache();
}

fn high_contrast_enabled() -> bool {
    let mut settings = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            Some((&mut settings as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && settings.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
}

fn is_dark_theme(theme: &str) -> bool {
    match theme {
        "Dark" => true,
        "Light" => false,
        _ => SYSTEM_DARK.load(Ordering::Relaxed),
    }
}

unsafe fn redraw_window_tree(hwnd: HWND) {
    let _ = RedrawWindow(
        hwnd,
        None,
        None,
        RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
}

unsafe fn create_control(
    parent: HWND,
    instance: HINSTANCE,
    class: PCWSTR,
    title: PCWSTR,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    id: usize,
) -> HWND {
    let style = if is_owner_draw_button_id(id) {
        WINDOW_STYLE((style.0 & !0xf) | BS_OWNERDRAW as u32)
    } else {
        style
    };
    let control = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        title,
        style,
        x,
        y,
        width,
        height,
        parent,
        child_id(id),
        instance,
        None,
    )
    .unwrap_or_default();
    install_child_paint_subclass(control, parent);
    if is_button_id(id) && !control.is_invalid() {
        let _ = SetWindowTheme(control, w!(""), w!(""));
    }
    control
}

unsafe fn create_modern_controls(hwnd: HWND, instance: HINSTANCE) {
    for (id, caption) in [
        (ID_PREFERENCES, "Preferences (collapsed)"),
        (ID_ACTIVITY, "Activity & updates (collapsed)"),
        (ID_SELECT_DISPLAYS, "Select all displays"),
        (ID_CLEAR_DISPLAYS, "Reset to all displays"),
        (ID_REFRESH_DISPLAYS, "Refresh displays"),
        (ID_TIMEOUT_PRESETS, "Timeout presets"),
    ] {
        create_control(
            hwnd,
            instance,
            w!("BUTTON"),
            PCWSTR(wide(caption).as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
            0,
            0,
            10,
            10,
            id,
        );
    }
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Protection"),
        WS_CHILD | WS_VISIBLE,
        0,
        0,
        10,
        10,
        ID_PROTECTION_TITLE,
    );
    set_text(
        GetDlgItem(hwnd, ID_TITLE as i32).unwrap_or_default(),
        "OLED Saver",
    );
    set_text(
        GetDlgItem(hwnd, ID_SUBTITLE as i32).unwrap_or_default(),
        "A little rest for your display.",
    );
    set_text(
        GetDlgItem(hwnd, ID_TIMEOUT_LABEL as i32).unwrap_or_default(),
        "Inactivity timeout (minutes)",
    );
    set_text(
        GetDlgItem(hwnd, ID_IDLE_LABEL as i32).unwrap_or_default(),
        "Activity detection",
    );
    set_text(
        GetDlgItem(hwnd, ID_DISPLAY_LABEL as i32).unwrap_or_default(),
        "Protected displays",
    );
    set_text(
        GetDlgItem(hwnd, ID_TEAMS_DETECTION as i32).unwrap_or_default(),
        "Pause for Teams activity",
    );
    for (index, (status, label)) in TEAMS_STATUS_OPTIONS.iter().enumerate() {
        let control = create_control(
            hwnd,
            instance,
            w!("BUTTON"),
            PCWSTR(wide(label).as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            0,
            0,
            10,
            10,
            ID_TEAMS_STATUS_START + index,
        );
        if let Some(state) = app_state_mut().as_ref() {
            let checked = state
                .settings
                .teams_prevent_statuses
                .iter()
                .any(|value| value == status);
            let _ = SendMessageW(
                control,
                BM_SETCHECK,
                WPARAM(usize::from(checked)),
                LPARAM(0),
            );
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                control,
                BOOL::from(state.settings.teams_detection_enabled),
            );
        }
    }
    create_control(
        hwnd,
        instance,
        w!("STATIC"),
        w!("Activity detection is starting."),
        WS_CHILD | WS_VISIBLE,
        0,
        0,
        10,
        10,
        ID_ACTIVITY_STATUS,
    );
    for (id, label) in [
        (ID_SAVE, "Apply timeout"),
        (ID_TIMEOUT_MINUS, "Decrease timeout"),
        (ID_TIMEOUT_PLUS, "Increase timeout"),
    ] {
        set_text(GetDlgItem(hwnd, id as i32).unwrap_or_default(), label);
    }
}

unsafe fn apply_control_fonts(hwnd: HWND, fonts: &UiFonts) {
    let mut child = GetWindow(hwnd, GW_CHILD).unwrap_or_default();
    while !child.is_invalid() {
        let id = GetDlgCtrlID(child) as usize;
        let font = match id {
            ID_TITLE => fonts.title,
            ID_COUNTDOWN => fonts.countdown,
            ID_PROTECTION_TITLE | ID_PREFERENCES | ID_ACTIVITY => fonts.heading,
            _ => fonts.body,
        };
        let _ = SendMessageW(child, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(0));
        if matches!(id, ID_THEME_COMBO | ID_IDLE_COMBO | ID_WAKE_SENSITIVITY) {
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            let _ = SendMessageW(
                child,
                0x0153,
                WPARAM(usize::MAX),
                LPARAM(scale_px(26, dpi) as isize),
            );
            let _ = SendMessageW(child, 0x0153, WPARAM(0), LPARAM(scale_px(28, dpi) as isize));
        }
        child = GetWindow(child, GW_HWNDNEXT).unwrap_or_default();
    }
}

unsafe fn install_action_tooltips(parent: HWND, instance: HINSTANCE) {
    let Ok(tips) = CreateWindowExW(
        WS_EX_TOPMOST,
        TOOLTIPS_CLASSW,
        PCWSTR::null(),
        WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP),
        0,
        0,
        0,
        0,
        parent,
        None,
        instance,
        None,
    ) else {
        return;
    };
    let _ = SendMessageW(tips, TTM_SETMAXTIPWIDTH, WPARAM(0), LPARAM(320));
    for (id, label) in [
        (ID_BLACKOUT, "Protect displays now (Ctrl+Alt+Shift+B)"),
        (ID_PAUSE, "Pause or resume the timer"),
        (ID_RESET, "Reset the inactivity timer"),
        (ID_SAVE, "Apply timeout (1-180 minutes)"),
        (ID_TIMEOUT_MINUS, "Decrease timeout"),
        (ID_TIMEOUT_PLUS, "Increase timeout"),
        (ID_SELECT_DISPLAYS, "Select all connected displays"),
        (
            ID_CLEAR_DISPLAYS,
            "Reset targeting to all displays, including newly connected displays",
        ),
        (ID_REFRESH_DISPLAYS, "Refresh connected displays"),
        (ID_TIMEOUT_PRESETS, "Choose a timeout preset"),
    ] {
        let Ok(child) = GetDlgItem(parent, id as i32) else {
            continue;
        };
        if let Some(state) = app_state_mut().as_mut() {
            state.tooltip_labels.push(wide(label));
            let text = state.tooltip_labels.last_mut().unwrap();
            let info = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: parent,
                uId: child.0 as usize,
                lpszText: PWSTR(text.as_mut_ptr()),
                ..Default::default()
            };
            let _ = SendMessageW(
                tips,
                TTM_ADDTOOLW,
                WPARAM(0),
                LPARAM((&info as *const TTTOOLINFOW) as isize),
            );
        }
    }
}

fn card_background(dark: bool) -> u32 {
    if high_contrast_enabled() {
        unsafe { GetSysColor(COLOR_WINDOW) }
    } else if dark {
        0x0025_2222
    } else {
        0x00fd_fdfd
    }
}

unsafe fn fill_control_background(hdc: HDC, rect: &RECT, dark: bool) {
    let color = card_background(dark);
    let _ = SetDCBrushColor(hdc, COLORREF(color));
    let brush = windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(DC_BRUSH).0);
    let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, rect, brush);
}

unsafe fn paint_control_background(hwnd: HWND, dc: HDC, rect: &RECT, dark: bool) {
    let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
    if parent == HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void) {
        let mut screen = RECT::default();
        let _ = GetWindowRect(hwnd, &mut screen);
        let mut origin = [windows::Win32::Foundation::POINT {
            x: screen.left,
            y: screen.top,
        }];
        let _ = MapWindowPoints(HWND::default(), parent, &mut origin);
        if renderer::blit_background_region(dc, origin[0].x, origin[0].y, rect.right, rect.bottom) {
            return;
        }
    }
    fill_control_background(dc, rect, dark);
}

fn is_static_id(id: usize) -> bool {
    matches!(
        id,
        ID_TITLE
            | ID_SUBTITLE
            | ID_COUNTDOWN
            | ID_STATUS
            | ID_TIMEOUT_LABEL
            | ID_IDLE_LABEL
            | ID_PROTECTION_TITLE
            | ID_DISPLAY_LABEL
            | ID_THEME_LABEL
            | ID_WAKE_SENSITIVITY_LABEL
            | ID_UPDATE_TITLE
            | ID_DIAGNOSTICS_DESCRIPTION
            | ID_UPDATE_STATUS
            | ID_ACTIVITY_STATUS
    )
}

unsafe fn paint_static_text(hwnd: HWND, target: Option<HDC>) {
    let mut paint = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    let dc = target.unwrap_or_else(|| BeginPaint(hwnd, &mut paint));
    let saved = SavedControlDc::new(dc);
    let mut rect = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect);
    renderer::paint_buffered_control(dc, rect, |dc| {
        let mut rect = rect;
        let dark = app_state_mut()
            .as_ref()
            .is_none_or(|state| is_dark_theme(&state.settings.theme));
        paint_control_background(hwnd, dc, &rect, dark);
        let color = if high_contrast_enabled() {
            GetSysColor(COLOR_WINDOWTEXT)
        } else if dark {
            0x00f5_f5f5
        } else {
            0x0024_2424
        };
        let _ = SetTextColor(dc, COLORREF(color));
        let _ = SetBkMode(dc, TRANSPARENT);
        let font = SendMessageW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0)).0;
        if font != 0 {
            let _ = SelectObject(
                dc,
                windows::Win32::Graphics::Gdi::HGDIOBJ(font as *mut c_void),
            );
        }
        let mut text = [0u16; 1024];
        let length = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut text).max(0)
            as usize;
        let multiline = matches!(
            GetDlgCtrlID(hwnd) as usize,
            ID_DIAGNOSTICS_DESCRIPTION | ID_UPDATE_STATUS | ID_ACTIVITY_STATUS
        );
        let format = DT_NOPREFIX
            | if multiline {
                windows::Win32::Graphics::Gdi::DT_WORDBREAK
            } else {
                DT_SINGLELINE | DT_VCENTER | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS
            };
        let _ = DrawTextW(dc, &mut text[..length], &mut rect, format);
    });
    drop(saved);
    if target.is_none() {
        let _ = EndPaint(hwnd, &paint);
    }
}

unsafe fn paint_checkbox(hwnd: HWND, target: Option<HDC>) {
    let mut paint = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    let dc = target.unwrap_or_else(|| BeginPaint(hwnd, &mut paint));
    let saved = SavedControlDc::new(dc);
    let mut rect = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect);
    renderer::paint_buffered_control(dc, rect, |dc| {
        let mut rect = rect;
        if let Some(state) = app_state_mut().as_ref() {
            let dark = is_dark_theme(&state.settings.theme);
            paint_control_background(hwnd, dc, &rect, dark);
            let enabled =
                windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd).as_bool();
            let checked =
                SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == BST_CHECKED.0 as isize;
            let text_color = if high_contrast_enabled() {
                GetSysColor(COLOR_WINDOWTEXT)
            } else if !enabled {
                if dark {
                    0x009b_9999
                } else {
                    0x0075_7272
                }
            } else if dark {
                0x00f5_f5f5
            } else {
                0x0024_2424
            };
            let _ = SetTextColor(dc, COLORREF(text_color));
            let _ = SetBkMode(dc, TRANSPARENT);
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            let mut glyph_rect = rect;
            glyph_rect.right = scale_px(22, dpi);
            let _ = SelectObject(dc, state.fonts.icon);
            let mut glyph = wide(if checked { "\u{E73A}" } else { "\u{E739}" });
            let _ = DrawTextW(
                dc,
                &mut glyph[..1],
                &mut glyph_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            let _ = SelectObject(dc, state.fonts.body);
            let mut text = [0u16; 512];
            let length = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut text)
                .max(0) as usize;
            rect.left = scale_px(32, dpi);
            let _ = DrawTextW(
                dc,
                &mut text[..length],
                &mut rect,
                DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOPREFIX
                    | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
            );
            if windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == hwnd {
                let _ = windows::Win32::Graphics::Gdi::DrawFocusRect(dc, &rect);
            }
        }
    });
    drop(saved);
    if target.is_none() {
        let _ = EndPaint(hwnd, &paint);
    }
}

fn is_combo_id(id: usize) -> bool {
    matches!(id, ID_THEME_COMBO | ID_IDLE_COMBO | ID_WAKE_SENSITIVITY)
}

unsafe fn paint_combo(hwnd: HWND, target: Option<HDC>) {
    let mut paint = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    let dc = target.unwrap_or_else(|| BeginPaint(hwnd, &mut paint));
    let saved = SavedControlDc::new(dc);
    let mut rect = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect);
    renderer::paint_buffered_control(dc, rect, |dc| {
        let mut rect = rect;
        if let Some(state) = app_state_mut().as_ref() {
            let dark = is_dark_theme(&state.settings.theme);
            paint_control_background(hwnd, dc, &rect, dark);
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            let _ = renderer::draw_button_surface(
                dc,
                rect,
                dark,
                high_contrast_colors(),
                false,
                false,
                windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == hwnd,
                dpi,
            );
            let color = if high_contrast_enabled() {
                GetSysColor(COLOR_WINDOWTEXT)
            } else if dark {
                0x00f5_f5f5
            } else {
                0x0024_2424
            };
            let _ = SetTextColor(dc, COLORREF(color));
            let _ = SetBkMode(dc, TRANSPARENT);
            let _ = SelectObject(dc, state.fonts.body);
            let mut text = [0u16; 256];
            let length = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut text)
                .max(0) as usize;
            let mut label = rect;
            label.left += scale_px(12, dpi);
            label.right -= scale_px(30, dpi);
            let _ = DrawTextW(
                dc,
                &mut text[..length],
                &mut label,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
            );
            let _ = SelectObject(dc, state.fonts.icon);
            rect.left = rect.right - scale_px(30, dpi);
            let mut arrow = [0xe70du16];
            let _ = DrawTextW(
                dc,
                &mut arrow,
                &mut rect,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    });
    drop(saved);
    if target.is_none() {
        let _ = EndPaint(hwnd, &paint);
    }
}

unsafe fn install_child_paint_subclass(child: HWND, parent: HWND) {
    if child.is_invalid() {
        return;
    }
    if !SetWindowSubclass(
        child,
        Some(composited_child_proc),
        CHILD_PAINT_SUBCLASS_ID,
        parent.0 as usize,
    )
    .as_bool()
    {
        diagnostics::write(
            "control_subclass_failed",
            &format!(
                "Failed to install native control renderer for control {}",
                GetDlgCtrlID(child)
            ),
        );
    }
}

unsafe extern "system" fn composited_child_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let id = GetDlgCtrlID(hwnd) as usize;
    if message == windows::Win32::UI::WindowsAndMessaging::WM_SETTEXT && is_static_id(id) {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_STYLE, WM_SETREDRAW};
        let visible = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
        if visible {
            let _ = SendMessageW(hwnd, WM_SETREDRAW, WPARAM(0), LPARAM(0));
        }
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        if visible {
            let _ = SendMessageW(hwnd, WM_SETREDRAW, WPARAM(1), LPARAM(0));
        }
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(0));
        return result;
    }
    if (message == WM_PAINT || message == WM_PRINTCLIENT) && is_combo_id(id) {
        paint_combo(
            hwnd,
            (message == WM_PRINTCLIENT).then_some(HDC(wparam.0 as *mut c_void)),
        );
        return LRESULT(0);
    }
    if (message == WM_PAINT || message == WM_PRINTCLIENT)
        && is_static_id(GetDlgCtrlID(hwnd) as usize)
    {
        paint_static_text(
            hwnd,
            (message == WM_PRINTCLIENT).then_some(HDC(wparam.0 as *mut c_void)),
        );
        return LRESULT(0);
    }
    if (message == WM_PAINT || message == WM_PRINTCLIENT)
        && is_checkbox_id(GetDlgCtrlID(hwnd) as usize)
    {
        paint_checkbox(
            hwnd,
            (message == WM_PRINTCLIENT).then_some(HDC(wparam.0 as *mut c_void)),
        );
        return LRESULT(0);
    }
    if message == WM_ERASEBKGND
        && (is_checkbox_id(GetDlgCtrlID(hwnd) as usize)
            || is_static_id(GetDlgCtrlID(hwnd) as usize)
            || is_combo_id(id))
    {
        return LRESULT(1);
    }
    if message == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(composited_child_proc), subclass_id);
    }
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    if is_combo_id(id) && matches!(message, WM_SETFOCUS | WM_KILLFOCUS | WM_KEYUP | 0x014e) {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(0));
    }
    if is_checkbox_id(GetDlgCtrlID(hwnd) as usize)
        && matches!(
            message,
            WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_LBUTTONUP | WM_KEYUP | BM_SETCHECK
        )
    {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(0));
    }
    if message == WM_SETFOCUS {
        let parent = HWND(ref_data as *mut c_void);
        if parent == HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void) {
            let mut child_rect = RECT::default();
            let mut client = RECT::default();
            let _ = GetWindowRect(hwnd, &mut child_rect);
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(parent, &mut client);
            let mut points = [
                windows::Win32::Foundation::POINT {
                    x: child_rect.left,
                    y: child_rect.top,
                },
                windows::Win32::Foundation::POINT {
                    x: child_rect.right,
                    y: child_rect.bottom,
                },
            ];
            let _ = MapWindowPoints(HWND::default(), parent, &mut points);
            let adjustment = if points[0].y < 0 {
                points[0].y - 12
            } else if points[1].y > client.bottom {
                points[1].y - client.bottom + 12
            } else {
                0
            };
            if adjustment != 0 {
                let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(parent);
                set_scroll_position(parent, GetScrollPos(parent, SB_VERT) + adjustment, dpi);
            }
        }
    }
    result
}

fn is_checkbox_id(id: usize) -> bool {
    matches!(
        id,
        ID_START_WITH_WINDOWS
            | ID_MINIMIZE_TO_TRAY
            | ID_HOTKEY_ENABLED
            | ID_DIAGNOSTICS
            | ID_TEAMS_DETECTION
            | ID_MEDIA_DETECTION
    ) || (ID_DISPLAY_START..ID_DISPLAY_START + MAX_DISPLAY_CHECKBOXES).contains(&id)
        || (ID_TEAMS_STATUS_START..ID_TEAMS_STATUS_START + TEAMS_STATUS_OPTIONS.len()).contains(&id)
}

fn is_button_id(id: usize) -> bool {
    is_checkbox_id(id) || is_owner_draw_button_id(id)
}

fn is_owner_draw_button_id(id: usize) -> bool {
    matches!(
        id,
        ID_BLACKOUT
            | ID_PAUSE
            | ID_RESET
            | ID_SAVE
            | ID_ACTION
            | ID_TIMEOUT_MINUS
            | ID_TIMEOUT_PLUS
            | ID_EXPORT_DIAGNOSTICS
            | ID_CHECK_UPDATES
            | ID_DOWNLOAD_UPDATE
            | ID_PREFERENCES
            | ID_ACTIVITY
            | ID_SELECT_DISPLAYS
            | ID_CLEAR_DISPLAYS
            | ID_REFRESH_DISPLAYS
            | ID_TIMEOUT_PRESETS
    )
}

unsafe fn current_layout(hwnd: HWND, dpi: u32) -> Layout {
    let mut client = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    let state = app_state_mut().as_ref();
    Layout::new(
        client.right * 96 / dpi.max(96) as i32,
        state.map_or(0, |state| state.display_checks.len()),
        state.is_some_and(|state| state.preferences_expanded),
        state.is_some_and(|state| state.activity_expanded),
    )
}

unsafe fn layout_controls(hwnd: HWND, dpi: u32, _scroll_offset: i32) {
    let layout = current_layout(hwnd, dpi);
    let width = layout.width;
    let inner = width - 96;
    let half = (inner - 24) / 2;
    let extra = if layout.stacked { 64 } else { 0 };
    let mut controls = vec![
        (ID_TITLE, 32, 18, width - 300, 38),
        (ID_SUBTITLE, 34, 60, width - 84, 24),
        (ID_THEME_COMBO, width - 218, 26, 122, 160),
        (ID_COUNTDOWN, 48, 108, 230, 68),
        (ID_STATUS, 48, 184, inner, 26),
        (ID_BLACKOUT, width - 208, 128, 44, 44),
        (ID_PAUSE, width - 154, 128, 44, 44),
        (ID_RESET, width - 100, 128, 44, 44),
        (ID_PROTECTION_TITLE, 48, 260, inner, 26),
        (ID_TIMEOUT_LABEL, 48, 300, half, 24),
        (ID_TIMEOUT_MINUS, 48, 330, 36, 36),
        (ID_TIMEOUT_EDIT, 90, 337, 56, 24),
        (ID_TIMEOUT_PLUS, 152, 330, 36, 36),
        (ID_SAVE, 198, 330, 36, 36),
        (ID_TIMEOUT_PRESETS, 244, 330, 36, 36),
        (
            ID_IDLE_LABEL,
            if layout.stacked { 48 } else { 48 + half + 24 },
            300 + extra,
            half.max(280),
            24,
        ),
        (
            ID_IDLE_COMBO,
            if layout.stacked { 48 } else { 48 + half + 24 },
            330 + extra,
            if layout.stacked { inner } else { half },
            160,
        ),
        (ID_ACTION, 48, 382 + extra, inner, 36),
        (ID_DISPLAY_LABEL, 48, 430 + extra, inner - 124, 24),
        (ID_SELECT_DISPLAYS, width - 162, 426 + extra, 30, 30),
        (ID_CLEAR_DISPLAYS, width - 122, 426 + extra, 30, 30),
        (ID_REFRESH_DISPLAYS, width - 82, 426 + extra, 30, 30),
        (
            ID_PREFERENCES,
            40,
            layout.preferences_y + 10,
            width - 80,
            38,
        ),
        (ID_ACTIVITY, 40, layout.activity_y + 10, width - 80, 38),
    ];
    for index in 0..MAX_DISPLAY_CHECKBOXES {
        controls.push((
            ID_DISPLAY_START + index,
            48,
            462 + extra + index as i32 * 32,
            inner,
            28,
        ));
    }
    if let Some(state) = app_state_mut().as_ref() {
        if state.preferences_expanded {
            let y = layout.preferences_y;
            controls.extend([
                (ID_START_WITH_WINDOWS, 48, y + 68, inner, 28),
                (ID_MINIMIZE_TO_TRAY, 48, y + 108, inner, 28),
                (ID_HOTKEY_ENABLED, 48, y + 148, inner, 28),
                (ID_WAKE_SENSITIVITY_LABEL, 48, y + 198, inner, 24),
                (ID_WAKE_SENSITIVITY, 48, y + 232, inner.min(360), 160),
            ]);
        }
        if state.activity_expanded {
            let y = layout.activity_y;
            controls.extend([
                (ID_TEAMS_DETECTION, 48, y + 64, inner, 28),
                (ID_MEDIA_DETECTION, 48, y + 208, inner, 28),
                (ID_DIAGNOSTICS, 48, y + 244, inner, 28),
                (ID_EXPORT_DIAGNOSTICS, 48, y + 284, inner.min(240), 36),
                (ID_DIAGNOSTICS_DESCRIPTION, 48, y + 328, inner, 40),
                (ID_ACTIVITY_STATUS, 48, y + 378, inner, 44),
                (ID_CHECK_UPDATES, 48, y + 438, (inner - 12) / 2, 36),
                (
                    ID_DOWNLOAD_UPDATE,
                    48 + (inner + 12) / 2,
                    y + 438,
                    (inner - 12) / 2,
                    36,
                ),
                (ID_UPDATE_STATUS, 48, y + 486, inner, 58),
            ]);
            for index in 0..TEAMS_STATUS_OPTIONS.len() {
                controls.push((
                    ID_TEAMS_STATUS_START + index,
                    60 + (index as i32 % 2) * (inner / 2),
                    y + 100 + (index as i32 / 2) * 32,
                    inner / 2 - 12,
                    28,
                ));
            }
        }
    }
    let scroll_px = GetScrollPos(hwnd, SB_VERT);
    use windows::Win32::UI::WindowsAndMessaging::{
        BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, SWP_HIDEWINDOW, SWP_NOCOPYBITS,
        SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE,
    };
    let mut positions = Vec::new();
    let mut child = GetWindow(hwnd, GW_CHILD).unwrap_or_default();
    while !child.is_invalid() {
        let id = GetDlgCtrlID(child) as usize;
        if let Some(&(_, x, y, w, h)) = controls.iter().find(|control| control.0 == id) {
            positions.push((
                child,
                scale_px(x, dpi),
                scale_px(y, dpi) - scroll_px,
                scale_px(w, dpi),
                scale_px(h, dpi),
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOREDRAW | SWP_NOCOPYBITS | SWP_SHOWWINDOW,
            ));
        } else {
            positions.push((
                child,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE
                    | SWP_NOZORDER
                    | SWP_NOREDRAW
                    | SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_HIDEWINDOW,
            ));
        }
        child = GetWindow(child, GW_HWNDNEXT).unwrap_or_default();
    }
    let positioned = (|| -> windows::core::Result<()> {
        let mut batch = BeginDeferWindowPos(positions.len() as i32)?;
        for &(child, x, y, width, height, flags) in &positions {
            batch = DeferWindowPos(batch, child, None, x, y, width, height, flags)?;
        }
        EndDeferWindowPos(batch)
    })();
    if positioned.is_err() {
        for (child, x, y, width, height, flags) in positions {
            let _ = SetWindowPos(child, None, x, y, width, height, flags);
        }
    }
    redraw_window_tree(hwnd);
}

unsafe fn update_scrollbar(hwnd: HWND, dpi: u32, scroll_offset: i32) {
    let mut client = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    let max_position = (scale_px(current_layout(hwnd, dpi).content_height, dpi)
        - (client.bottom - client.top))
        .max(0);
    let _ = SetScrollRange(hwnd, SB_VERT, 0, max_position, BOOL(1));
    let position = scale_px(scroll_offset, dpi).clamp(0, max_position);
    if let Some(state) = app_state_mut().as_mut() {
        state.scroll_offset = position * 96 / dpi.max(96) as i32;
    }
    let _ = SetScrollPos(hwnd, SB_VERT, position, BOOL(1));
}

unsafe fn set_scroll_position(hwnd: HWND, position_px: i32, dpi: u32) {
    let mut client = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    let max_position = (scale_px(current_layout(hwnd, dpi).content_height, dpi)
        - (client.bottom - client.top))
        .max(0);
    let position_px = position_px.clamp(0, max_position);
    let scroll_offset = (position_px * 96 / dpi.max(96) as i32).max(0);
    if let Some(state) = app_state_mut().as_mut() {
        state.scroll_offset = scroll_offset;
    }
    let _ = SetScrollPos(hwnd, SB_VERT, position_px, BOOL(1));
    layout_controls(hwnd, dpi, scroll_offset);
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(0));
}

unsafe fn refresh_display_controls(state: &mut AppState, instance: HINSTANCE) {
    for checkbox in state.display_checks.drain(..) {
        let _ = DestroyWindow(checkbox.hwnd);
    }

    let monitors = get_connected_monitors();
    let names = oled_saver::displays::active_display_names();
    for (index, (id, bounds)) in monitors.iter().take(MAX_DISPLAY_CHECKBOXES).enumerate() {
        let fallback;
        let (name, internal) = if let Some(display) = names.get(id) {
            (display.name.as_str(), display.internal)
        } else {
            fallback = oled_saver::displays::fallback_name(id);
            (fallback.as_str(), false)
        };
        let label = wide(&oled_saver::displays::label(
            name,
            bounds.left == 0 && bounds.top == 0,
            internal,
            bounds.width(),
            bounds.height(),
        ));
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            PCWSTR(label.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            30,
            532 + index as i32 * 25,
            650,
            24,
            state.hwnd,
            child_id(ID_DISPLAY_START + index),
            instance,
            None,
        )
        .unwrap_or_default();
        if !hwnd.is_invalid() {
            let _ = SetWindowTheme(hwnd, w!(""), w!(""));
            install_child_paint_subclass(hwnd, state.hwnd);
            let _ = SendMessageW(
                hwnd,
                WM_SETFONT,
                WPARAM(state.fonts.body.0 as usize),
                LPARAM(0),
            );
            state.display_checks.push(DisplayCheckbox {
                hwnd,
                id: id.clone(),
            });
        }
    }
    sync_display_checkbox_states(state);
    if monitors.len() > MAX_DISPLAY_CHECKBOXES {
        set_text(
            state.status,
            "Only the first 8 connected displays can be targeted.",
        );
    }
}

unsafe fn sync_display_checkbox_states(state: &AppState) {
    let monitors = get_connected_monitors();
    let selected =
        effective_display_selection(&monitors, state.settings.selected_display_ids.as_deref());
    let selected_ids: HashSet<String> = selected.iter().map(|(id, _)| id.to_lowercase()).collect();
    for id in [ID_SELECT_DISPLAYS, ID_CLEAR_DISPLAYS] {
        if let Ok(control) = GetDlgItem(state.hwnd, id as i32) {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(control, BOOL(1));
        }
    }
    for checkbox in &state.display_checks {
        let checked = selected_ids.contains(&checkbox.id.to_lowercase());
        let _ = SendMessageW(
            checkbox.hwnd,
            BM_SETCHECK,
            WPARAM(if checked {
                BST_CHECKED.0 as usize
            } else {
                BST_UNCHECKED.0 as usize
            }),
            LPARAM(0),
        );
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(checkbox.hwnd, BOOL(1));
    }
}

unsafe fn update_selected_displays(state: &mut AppState) {
    let selected: Vec<String> = state
        .display_checks
        .iter()
        .filter(|checkbox| {
            SendMessageW(checkbox.hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0
                == BST_CHECKED.0 as isize
        })
        .map(|checkbox| checkbox.id.clone())
        .collect();
    state.settings.selected_display_ids = Some(selected);
    sync_display_checkbox_states(state);
    match state.settings.save_to(&local_app_data_path()) {
        Ok(()) => set_text(state.status, "Display selection saved."),
        Err(error) => set_text(state.status, &format!("Could not save settings: {error}")),
    }
}

fn scale_px(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

unsafe extern "system" fn main_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if (message == WM_TIMER && wparam.0 == TIMER_ID)
        || matches!(
            message,
            WM_COMMAND
                | WM_ACTIVITY_UPDATED
                | WM_UPDATE_CHECKED
                | WM_SETTINGCHANGE
                | WM_THEMECHANGED
                | WM_DISPLAYCHANGE
        )
    {
        crate::slint_ui::schedule_sync(message == WM_COMMAND && (wparam.0 >> 16) <= 1);
    }
    if message == WM_GETMINMAXINFO {
        let limits = &mut *(lparam.0 as *mut MINMAXINFO);
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
        limits.ptMinTrackSize.x = scale_px(520, dpi);
        limits.ptMinTrackSize.y = scale_px(480, dpi);
        return LRESULT(0);
    }
    if message == WM_DPICHANGED {
        let dpi = (wparam.0 as u32 & 0xffff).max(96);
        let suggested = &*(lparam.0 as *const RECT);
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            suggested.left,
            suggested.top,
            suggested.right - suggested.left,
            suggested.bottom - suggested.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        fit_window_to_work_area(hwnd);
        let scroll_offset = app_state_mut()
            .as_ref()
            .map(|state| state.scroll_offset)
            .unwrap_or(0);
        update_scrollbar(hwnd, dpi, scroll_offset);
        layout_controls(hwnd, dpi, scroll_offset);
        if let Some(state) = app_state_mut().as_mut() {
            let old_fonts = std::mem::replace(&mut state.fonts, UiFonts::new(dpi));
            apply_control_fonts(hwnd, &state.fonts);
            drop(old_fonts);
            if let Err(error) = update_app_icons(state) {
                set_text(
                    state.status,
                    &format!("Could not refresh application icons: {error}"),
                );
            }
            refresh_window_appearance(state);
        }
        redraw_window_tree(hwnd);
        return LRESULT(0);
    }
    if message == WM_INPUT {
        if RAW_INPUT_ACTIVE.load(Ordering::Acquire) {
            process_raw_input(lparam);
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_DISPLAYCHANGE {
        if let Some(positions) = ABSOLUTE_MOUSE_POSITIONS.get() {
            positions.lock().unwrap().clear();
        }
        if let Some(state) = app_state_mut().as_mut() {
            diagnostics::write("windows.display-change", "");
            refresh_display_controls(state, GetModuleHandleW(None).unwrap_or_default().into());
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            update_scrollbar(hwnd, dpi, state.scroll_offset);
            layout_controls(hwnd, dpi, state.scroll_offset);
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_INPUT_DEVICE_CHANGE {
        if wparam.0 == 2 {
            if let Some(positions) = ABSOLUTE_MOUSE_POSITIONS.get() {
                positions.lock().unwrap().remove(&(lparam.0 as isize));
            }
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_COMMAND {
        match wparam.0 & 0xffff {
            ID_TRAY_OPEN => {
                restore_from_tray(hwnd);
                return LRESULT(0);
            }
            ID_TRAY_EXIT => {
                let _ = PostMessageW(hwnd, WM_TRAY_EXIT, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            _ => {}
        }
        let state = app_state_mut();
        if state.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let state = &mut *state;
        match wparam.0 & 0xffff {
            ID_SELECT_DISPLAYS => {
                for checkbox in &state.display_checks {
                    let _ = SendMessageW(checkbox.hwnd, BM_SETCHECK, WPARAM(1), LPARAM(0));
                }
                update_selected_displays(state);
            }
            ID_CLEAR_DISPLAYS => {
                let previous = state.settings.selected_display_ids.take();
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.selected_display_ids = previous;
                    set_text(
                        state.status,
                        &format!("Could not reset display selection: {error}"),
                    );
                }
                sync_display_checkbox_states(state);
            }
            ID_TIMEOUT_PRESETS => {
                if let Ok(menu) = CreatePopupMenu() {
                    for minutes in [1, 2, 5, 10, 15, 30] {
                        let _ = AppendMenuW(
                            menu,
                            MF_STRING,
                            ID_PRESET_START + minutes,
                            PCWSTR(wide(&format!("{minutes} minutes")).as_ptr()),
                        );
                    }
                    let mut bounds = RECT::default();
                    let _ = GetWindowRect(
                        GetDlgItem(hwnd, ID_TIMEOUT_PRESETS as i32).unwrap_or_default(),
                        &mut bounds,
                    );
                    let selected = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD,
                        bounds.left,
                        bounds.bottom,
                        0,
                        hwnd,
                        None,
                    )
                    .0;
                    let _ = DestroyMenu(menu);
                    if selected > 0 {
                        let _ =
                            PostMessageW(hwnd, WM_COMMAND, WPARAM(selected as usize), LPARAM(0));
                    }
                }
            }
            id if [1, 2, 5, 10, 15, 30]
                .iter()
                .any(|minutes| id == ID_PRESET_START + minutes) =>
            {
                set_text(state.timeout, &(id - ID_PRESET_START).to_string());
                save_timeout(state);
            }
            ID_REFRESH_DISPLAYS => {
                refresh_display_controls(state, GetModuleHandleW(None).unwrap_or_default().into());
                let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
                update_scrollbar(hwnd, dpi, state.scroll_offset);
                layout_controls(hwnd, dpi, state.scroll_offset);
            }
            ID_PREFERENCES | ID_ACTIVITY => {
                let preferences = wparam.0 & 0xffff == ID_PREFERENCES;
                if preferences {
                    state.preferences_expanded = !state.preferences_expanded;
                } else {
                    state.activity_expanded = !state.activity_expanded;
                }
                let expanded = if preferences {
                    state.preferences_expanded
                } else {
                    state.activity_expanded
                };
                let id = if preferences {
                    ID_PREFERENCES
                } else {
                    ID_ACTIVITY
                };
                set_text(
                    GetDlgItem(hwnd, id as i32).unwrap_or_default(),
                    &format!(
                        "{} ({})",
                        if preferences {
                            "Preferences"
                        } else {
                            "Activity & updates"
                        },
                        if expanded { "expanded" } else { "collapsed" }
                    ),
                );
                let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
                update_scrollbar(hwnd, dpi, state.scroll_offset);
                layout_controls(hwnd, dpi, state.scroll_offset);
            }
            ID_BLACKOUT => start_blackout_with_action(state, "BlackoutOverlay"),
            ID_PAUSE => {
                state.paused = !state.paused;
                if !state.paused {
                    reset_idle_baseline();
                }
                set_text(
                    GetDlgItem(hwnd, ID_PAUSE as i32).unwrap_or_default(),
                    if state.paused {
                        "Resume Timer"
                    } else {
                        "Pause Timer"
                    },
                );
            }
            ID_RESET => reset_idle_baseline(),
            ID_ACTION => {
                if state.settings.screen_action == "HardwarePowerOff" {
                    state.settings.screen_action = "BlackoutOverlay".into();
                    set_text(state.action, "Action: OLED blackout overlay");
                    set_text(
                        GetDlgItem(hwnd, ID_BLACKOUT as i32).unwrap_or_default(),
                        "Blackout Now",
                    );
                } else {
                    state.settings.screen_action = "HardwarePowerOff".into();
                    set_text(state.action, "Action: Hardware screen power off");
                    set_text(
                        GetDlgItem(hwnd, ID_BLACKOUT as i32).unwrap_or_default(),
                        "Turn Off Screens Now",
                    );
                }
                sync_display_checkbox_states(state);
                match state.settings.save_to(&local_app_data_path()) {
                    Ok(()) => set_text(state.status, "Screen action saved."),
                    Err(error) => {
                        set_text(state.status, &format!("Could not save settings: {error}"))
                    }
                }
            }
            ID_TRAY_BLACKOUT => start_blackout(state),
            ID_TRAY_PAUSE => {
                state.paused = !state.paused;
                if !state.paused {
                    reset_idle_baseline();
                }
                set_text(
                    GetDlgItem(hwnd, ID_PAUSE as i32).unwrap_or_default(),
                    if state.paused {
                        "Resume Timer"
                    } else {
                        "Pause Timer"
                    },
                );
            }
            ID_START_WITH_WINDOWS => {
                let enabled =
                    SendMessageW(state.start_with_windows, BM_GETCHECK, WPARAM(0), LPARAM(0)).0
                        as u32
                        == BST_CHECKED.0;
                let previous = state.settings.start_with_windows;
                match update_startup_registration(enabled) {
                    Ok(()) => {
                        state.settings.start_with_windows = enabled;
                        if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                            state.settings.start_with_windows = previous;
                            let _ = update_startup_registration(previous);
                            let _ = SendMessageW(
                                state.start_with_windows,
                                BM_SETCHECK,
                                WPARAM(if previous {
                                    BST_CHECKED.0 as usize
                                } else {
                                    BST_UNCHECKED.0 as usize
                                }),
                                LPARAM(0),
                            );
                            set_text(
                                state.status,
                                &format!("Could not save startup preference: {error}"),
                            );
                        } else {
                            set_text(
                                state.status,
                                if enabled {
                                    "Starts with Windows, minimized to the system tray."
                                } else {
                                    "Windows startup disabled."
                                },
                            );
                        }
                    }
                    Err(error) => {
                        let _ = SendMessageW(
                            state.start_with_windows,
                            BM_SETCHECK,
                            WPARAM(if previous {
                                BST_CHECKED.0 as usize
                            } else {
                                BST_UNCHECKED.0 as usize
                            }),
                            LPARAM(0),
                        );
                        set_text(
                            state.status,
                            &format!("Could not update Windows startup entry: {error}"),
                        );
                    }
                }
            }
            ID_MINIMIZE_TO_TRAY => {
                let enabled =
                    SendMessageW(state.minimize_to_tray, BM_GETCHECK, WPARAM(0), LPARAM(0)).0
                        as u32
                        == BST_CHECKED.0;
                let previous = state.settings.minimize_to_tray_on_close;
                state.settings.minimize_to_tray_on_close = enabled;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.minimize_to_tray_on_close = previous;
                    let _ = SendMessageW(
                        state.minimize_to_tray,
                        BM_SETCHECK,
                        WPARAM(if previous {
                            BST_CHECKED.0 as usize
                        } else {
                            BST_UNCHECKED.0 as usize
                        }),
                        LPARAM(0),
                    );
                    set_text(
                        state.status,
                        &format!("Could not save tray preference: {error}"),
                    );
                } else {
                    set_text(
                        state.status,
                        if enabled {
                            "Closing the window keeps OLED Saver running in the tray."
                        } else {
                            "Closing the window exits OLED Saver."
                        },
                    );
                }
            }
            ID_HOTKEY_ENABLED => {
                let enabled = SendMessageW(state.hotkey_enabled, BM_GETCHECK, WPARAM(0), LPARAM(0))
                    .0 as u32
                    == BST_CHECKED.0;
                let previous = state.settings.hotkey_enabled;
                let registration = if enabled {
                    RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x42)
                } else {
                    UnregisterHotKey(hwnd, HOTKEY_ID)
                };
                if registration.is_err() {
                    let _ = SendMessageW(
                        state.hotkey_enabled,
                        BM_SETCHECK,
                        WPARAM(if previous {
                            BST_CHECKED.0 as usize
                        } else {
                            BST_UNCHECKED.0 as usize
                        }),
                        LPARAM(0),
                    );
                    set_text(state.status, "Could not update Ctrl+Alt+Shift+B hotkey.");
                } else {
                    state.settings.hotkey_enabled = enabled;
                    if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                        state.settings.hotkey_enabled = previous;
                        if previous {
                            let _ = RegisterHotKey(
                                hwnd,
                                HOTKEY_ID,
                                MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                                0x42,
                            );
                        } else {
                            let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
                        }
                        let _ = SendMessageW(
                            state.hotkey_enabled,
                            BM_SETCHECK,
                            WPARAM(if previous {
                                BST_CHECKED.0 as usize
                            } else {
                                BST_UNCHECKED.0 as usize
                            }),
                            LPARAM(0),
                        );
                        set_text(
                            state.status,
                            &format!("Could not save hotkey setting: {error}"),
                        );
                    } else {
                        set_text(
                            state.status,
                            if enabled {
                                "Ctrl+Alt+Shift+B hotkey enabled."
                            } else {
                                "Ctrl+Alt+Shift+B hotkey disabled."
                            },
                        );
                    }
                }
            }
            ID_DIAGNOSTICS => {
                let enabled =
                    SendMessageW(state.diagnostics_enabled, BM_GETCHECK, WPARAM(0), LPARAM(0)).0
                        as u32
                        == BST_CHECKED.0;
                let previous = state.settings.diagnostics_enabled;
                state.settings.diagnostics_enabled = enabled;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.diagnostics_enabled = previous;
                    let _ = SendMessageW(
                        state.diagnostics_enabled,
                        BM_SETCHECK,
                        WPARAM(if previous {
                            BST_CHECKED.0 as usize
                        } else {
                            BST_UNCHECKED.0 as usize
                        }),
                        LPARAM(0),
                    );
                    set_text(
                        state.status,
                        &format!("Could not save diagnostics preference: {error}"),
                    );
                } else {
                    diagnostics::set_enabled(enabled);
                    set_text(
                        state.status,
                        if enabled {
                            "Local diagnostic logging enabled."
                        } else {
                            "Diagnostic logging disabled."
                        },
                    );
                    log_diagnostic_context(state);
                }
            }
            ID_TEAMS_DETECTION => {
                let enabled = SendMessageW(state.teams_detection, BM_GETCHECK, WPARAM(0), LPARAM(0))
                    .0 as u32
                    == BST_CHECKED.0;
                let previous = state.settings.teams_detection_enabled;
                state.settings.teams_detection_enabled = enabled;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.teams_detection_enabled = previous;
                    let _ = SendMessageW(
                        state.teams_detection,
                        BM_SETCHECK,
                        WPARAM(if previous {
                            BST_CHECKED.0 as usize
                        } else {
                            BST_UNCHECKED.0 as usize
                        }),
                        LPARAM(0),
                    );
                    set_text(
                        state.status,
                        &format!("Could not save Teams detection preference: {error}"),
                    );
                } else {
                    TEAMS_DETECTION_ENABLED.store(enabled, Ordering::Release);
                    state.activity.teams_statuses.clear();
                    state.activity.teams_in_call = false;
                    set_text(
                        state.status,
                        if enabled {
                            "Teams activity detection enabled."
                        } else {
                            "Teams activity detection disabled."
                        },
                    );
                }
            }
            ID_MEDIA_DETECTION => {
                let enabled = SendMessageW(state.media_detection, BM_GETCHECK, WPARAM(0), LPARAM(0))
                    .0 as u32
                    == BST_CHECKED.0;
                let previous = state.settings.media_playback_detection_enabled;
                state.settings.media_playback_detection_enabled = enabled;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.media_playback_detection_enabled = previous;
                    let _ = SendMessageW(
                        state.media_detection,
                        BM_SETCHECK,
                        WPARAM(if previous {
                            BST_CHECKED.0 as usize
                        } else {
                            BST_UNCHECKED.0 as usize
                        }),
                        LPARAM(0),
                    );
                    set_text(
                        state.status,
                        &format!("Could not save media detection preference: {error}"),
                    );
                } else {
                    MEDIA_DETECTION_ENABLED.store(enabled, Ordering::Release);
                    state.activity.media_source = None;
                    set_text(
                        state.status,
                        if enabled {
                            "Media playback detection enabled."
                        } else {
                            "Media playback detection disabled."
                        },
                    );
                }
            }
            ID_EXPORT_DIAGNOSTICS => export_diagnostics(hwnd, state),
            ID_CHECK_UPDATES => begin_update_check(hwnd, state),
            ID_DOWNLOAD_UPDATE => open_update_download(hwnd, state),
            ID_WAKE_SENSITIVITY if (wparam.0 >> 16) as u16 == 1 => {
                let selected = SendMessageW(state.wake_sensitivity, 0x0147, WPARAM(0), LPARAM(0)).0;
                let sensitivity = match selected {
                    0 => 4,
                    2 => 25,
                    _ => 10,
                };
                let previous = state.settings.wake_sensitivity_pixels;
                state.settings.wake_sensitivity_pixels = sensitivity;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.wake_sensitivity_pixels = previous;
                    WAKE_SENSITIVITY.store(previous as i32, Ordering::Release);
                    let old_index = if previous <= 5 {
                        0
                    } else if previous >= 20 {
                        2
                    } else {
                        1
                    };
                    let _ =
                        SendMessageW(state.wake_sensitivity, 0x014e, WPARAM(old_index), LPARAM(0));
                    set_text(
                        state.status,
                        &format!("Could not save wake sensitivity: {error}"),
                    );
                } else {
                    WAKE_SENSITIVITY.store(sensitivity as i32, Ordering::Release);
                    set_text(
                        state.status,
                        &format!("Mouse wake sensitivity set to {sensitivity} px."),
                    );
                }
            }
            ID_TIMEOUT_MINUS => adjust_timeout(state, -1),
            ID_TIMEOUT_PLUS => adjust_timeout(state, 1),
            ID_THEME_COMBO if (wparam.0 >> 16) as u16 == 1 => {
                let selected = SendMessageW(state.theme, 0x0147, WPARAM(0), LPARAM(0)).0;
                state.settings.theme = match selected {
                    1 => "Light",
                    2 => "Dark",
                    _ => "System",
                }
                .into();
                refresh_window_appearance(state);
                match state.settings.save_to(&local_app_data_path()) {
                    Ok(()) => set_text(state.status, "Theme preference saved."),
                    Err(error) => {
                        set_text(state.status, &format!("Could not save settings: {error}"))
                    }
                }
                redraw_window_tree(hwnd);
            }
            ID_IDLE_COMBO if (wparam.0 >> 16) as u16 == 1 => {
                let selected = SendMessageW(state.idle_mode, 0x0147, WPARAM(0), LPARAM(0)).0;
                state.settings.idle_mode = if selected == 1 {
                    "KeyboardAndMouse"
                } else {
                    "KeyboardOnly"
                }
                .into();
                reset_idle_baseline();
                match state.settings.save_to(&local_app_data_path()) {
                    Ok(()) => set_text(state.status, "Idle detection preference saved."),
                    Err(error) => {
                        set_text(state.status, &format!("Could not save settings: {error}"))
                    }
                }
            }
            id if (ID_DISPLAY_START..ID_DISPLAY_START + MAX_DISPLAY_CHECKBOXES).contains(&id) => {
                update_selected_displays(state);
            }
            id if (ID_TEAMS_STATUS_START..ID_TEAMS_STATUS_START + TEAMS_STATUS_OPTIONS.len())
                .contains(&id) =>
            {
                let previous = state.settings.teams_prevent_statuses.clone();
                state.settings.teams_prevent_statuses = TEAMS_STATUS_OPTIONS
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| {
                        GetDlgItem(hwnd, (ID_TEAMS_STATUS_START + index) as i32)
                            .ok()
                            .is_some_and(|control| {
                                SendMessageW(control, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
                            })
                    })
                    .map(|(_, (status, _))| (*status).to_owned())
                    .collect();
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.teams_prevent_statuses = previous;
                    set_text(
                        state.status,
                        &format!("Could not save Teams statuses: {error}"),
                    );
                    for (index, (status, _)) in TEAMS_STATUS_OPTIONS.iter().enumerate() {
                        if let Ok(control) =
                            GetDlgItem(hwnd, (ID_TEAMS_STATUS_START + index) as i32)
                        {
                            let checked = state
                                .settings
                                .teams_prevent_statuses
                                .iter()
                                .any(|value| value == status);
                            let _ = SendMessageW(
                                control,
                                BM_SETCHECK,
                                WPARAM(usize::from(checked)),
                                LPARAM(0),
                            );
                        }
                    }
                }
            }
            ID_NOTIFICATION_BANNERS => {
                let previous = state.settings.show_notification_banners;
                state.settings.show_notification_banners = lparam.0 != 0;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.show_notification_banners = previous;
                    set_text(
                        state.status,
                        &format!("Could not save banner preference: {error}"),
                    );
                } else {
                    set_text(state.status, "Notification banner preference saved.");
                    let _ = PostMessageW(hwnd, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
                }
            }
            ID_MINIMIZE_FULLSCREEN => {
                let previous = state.settings.minimize_fullscreen_after_blackout;
                state.settings.minimize_fullscreen_after_blackout = lparam.0 != 0;
                if let Err(error) = state.settings.save_to(&local_app_data_path()) {
                    state.settings.minimize_fullscreen_after_blackout = previous;
                    set_text(
                        state.status,
                        &format!("Could not save fullscreen preference: {error}"),
                    );
                } else {
                    if !state.settings.minimize_fullscreen_after_blackout {
                        cancel_fullscreen_timer(state);
                    }
                    set_text(state.status, "Fullscreen minimization preference saved.");
                }
            }
            ID_SAVE => save_timeout(state),
            _ => {}
        }
        for index in 0..TEAMS_STATUS_OPTIONS.len() {
            if let Ok(control) = GetDlgItem(hwnd, (ID_TEAMS_STATUS_START + index) as i32) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                    control,
                    BOOL::from(state.settings.teams_detection_enabled),
                );
            }
            update_activity_summary(state);
        }
        return LRESULT(0);
    }
    if message == WM_ACTIVITY_UPDATED {
        let activity = ACTIVITY_RESULT
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap()
            .take();
        if let (Some(state), Some(activity)) = (app_state_mut().as_mut(), activity) {
            if state.activity != activity {
                diagnostics::write(
                    "watchers.activity_changed",
                    &format!(
                        "teams_running={} teams_statuses={} teams_in_call={} media_active={}",
                        activity.teams_running,
                        activity.teams_statuses.join(","),
                        activity.teams_in_call,
                        activity.media_source.is_some()
                    ),
                );
                state.activity = activity;
                update_activity_summary(state);
                update_countdown();
            }
        }
        return LRESULT(0);
    }

    if message == WM_TIMER {
        if wparam.0 == FULLSCREEN_TIMER_ID {
            if let Some(state) = app_state_mut().as_mut() {
                minimize_pending_fullscreen(state);
            }
            return LRESULT(0);
        }
        if wparam.0 == CONTROLLER_TIMER_ID {
            poll_controllers();
            let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(
                hwnd,
                CONTROLLER_TIMER_ID,
                controller_poll_interval_ms(),
                None,
            );
            return LRESULT(0);
        }
        update_countdown();
        return LRESULT(0);
    }
    if message == WM_VSCROLL {
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96);
        let current = GetScrollPos(hwnd, SB_VERT);
        let page = {
            let mut client = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
            (client.bottom - client.top).saturating_sub(scale_px(32, dpi))
        };
        let next = match (wparam.0 & 0xffff) as i32 {
            value if value == SB_LINEUP.0 => current - scale_px(32, dpi),
            value if value == SB_LINEDOWN.0 => current + scale_px(32, dpi),
            value if value == SB_PAGEUP.0 => current - page,
            value if value == SB_PAGEDOWN.0 => current + page,
            value if value == SB_THUMBPOSITION.0 || value == SB_THUMBTRACK.0 => {
                ((wparam.0 >> 16) & 0xffff) as i32
            }
            _ => current,
        };
        set_scroll_position(hwnd, next, dpi);
        return LRESULT(0);
    }
    if message == WM_MOUSEWHEEL {
        let delta = ((wparam.0 >> 16) as u16 as i16) as i32;
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96);
        let current = GetScrollPos(hwnd, SB_VERT);
        set_scroll_position(hwnd, current - (delta / 120) * scale_px(48, dpi), dpi);
        return LRESULT(0);
    }
    if message == SHOW_APP_MESSAGE.load(Ordering::Acquire) && message != 0 {
        restore_from_tray(hwnd);
        return LRESULT(0);
    }
    if message == WM_UPDATE_CHECKED {
        let result = UPDATE_RESULT
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap()
            .take();
        if let Some(state) = app_state_mut().as_mut() {
            state.update_busy = false;
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                GetDlgItem(hwnd, ID_CHECK_UPDATES as i32).unwrap_or_default(),
                BOOL(1),
            );
            match result {
                Some(Ok(Some((version, url)))) => {
                    state.update_url = Some(url);
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                        state.download_update,
                        BOOL(1),
                    );
                    set_text(
                        state.update_status,
                        &format!(
                            "Version {version} is available. Open the verified GitHub download."
                        ),
                    );
                    diagnostics::write("updates.available", &format!("version={version}"));
                }
                Some(Ok(None)) => {
                    state.update_url = None;
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                        state.download_update,
                        BOOL(0),
                    );
                    set_text(
                        state.update_status,
                        &format!("You're up to date (v{}).", env!("CARGO_PKG_VERSION")),
                    );
                    diagnostics::write("updates.current", "");
                }
                Some(Err(error)) => {
                    state.update_url = None;
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                        state.download_update,
                        BOOL(0),
                    );
                    set_text(
                        state.update_status,
                        &format!("Could not check for updates: {error}"),
                    );
                    diagnostics::write("updates.failed", &error);
                }
                None => {
                    set_text(
                        state.update_status,
                        "Update check completed without a result.",
                    );
                }
            }
        }
        return LRESULT(0);
    }
    if message == WM_TRAY_CALLBACK {
        match lparam.0 as u32 {
            WM_LBUTTONDBLCLK => restore_from_tray(hwnd),
            WM_RBUTTONUP => show_tray_menu(hwnd),
            _ => {}
        }
        return LRESULT(0);
    }
    if message == WM_SHOWWINDOW && wparam.0 == 0 {
        renderer::clear_cache();
    }
    if message == WM_SHOWWINDOW && wparam.0 != 0 {
        if let Some(state) = app_state_mut().as_mut() {
            refresh_window_appearance(state);
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let taskbar_message = TASKBAR_CREATED_MESSAGE.load(Ordering::Acquire);
    if taskbar_message != 0 && message == taskbar_message {
        if let Some(state) = app_state_mut().as_mut() {
            state.tray_registered = false;
            if let Err(error) = register_tray_icon(state) {
                set_text(
                    state.status,
                    &format!("Could not restore system tray icon: {error}"),
                );
            }
        }
        return LRESULT(0);
    }
    if message == WM_SIZE {
        if wparam.0 as u32 == SIZE_MINIMIZED {
            renderer::clear_cache();
            if let Some(state) = app_state_mut().as_ref() {
                if state.settings.minimize_to_tray_on_close && state.tray_registered {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    return LRESULT(0);
                }
                return LRESULT(0);
            }
        }
        if let Some(state) = app_state_mut().as_ref() {
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            update_scrollbar(hwnd, dpi, state.scroll_offset);
            layout_controls(hwnd, dpi, state.scroll_offset);
        }
    }
    if message == WM_HOTKEY && wparam.0 as i32 == HOTKEY_ID {
        if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
            PostMessageW(hwnd, WM_WAKE_BLACKOUT, WPARAM(0), LPARAM(0)).ok();
        } else {
            if let Some(state) = app_state_mut().as_mut() {
                start_blackout(state);
            }
        }
        return LRESULT(0);
    }
    if message == WM_WAKE_BLACKOUT {
        if let Some(state) = app_state_mut().as_mut() {
            wake_from_blackout(state);
        }
        return LRESULT(0);
    }
    if message == WM_RESTACK_BLACKOUT {
        BLACKOUT_RESTACK_PENDING.store(false, Ordering::Release);
        ensure_blackout_above_other_windows();
        return LRESULT(0);
    }
    if message == WM_CLOSE {
        if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
            if let Some(state) = app_state_mut().as_mut() {
                wake_from_blackout(state);
            }
        }
        if let Some(state) = app_state_mut().as_ref() {
            if state.settings.minimize_to_tray_on_close && state.tray_registered {
                let _ = ShowWindow(hwnd, SW_HIDE);
                crate::slint_ui::hide();
                return LRESULT(0);
            }
        }
        DestroyWindow(hwnd).ok();
        return LRESULT(0);
    }
    if message == WM_TRAY_EXIT {
        if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
            if let Some(state) = app_state_mut().as_mut() {
                wake_from_blackout(state);
            }
        }
        DestroyWindow(hwnd).ok();
        return LRESULT(0);
    }
    if message == WM_DESTROY {
        WATCHERS_STOP.store(true, Ordering::Release);
        if let Some(state) = app_state_mut().as_mut() {
            cancel_fullscreen_timer(state);
            unregister_tray_icon(state);
        }
        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_ID);
        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, CONTROLLER_TIMER_ID);
        let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
        crate::slint_ui::quit();
        return LRESULT(0);
    }
    if message == WM_SETTINGCHANGE
        || message == WM_THEMECHANGED
        || message == WM_DWMCOMPOSITIONCHANGED
    {
        if let Some(state) = app_state_mut().as_mut() {
            refresh_window_appearance(state);
        }
        redraw_window_tree(hwnd);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if message == WM_MEASUREITEM {
        let item = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
        item.itemHeight =
            scale_px(28, windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96)) as u32;
        return LRESULT(1);
    }
    if message == WM_DRAWITEM {
        let item = &*(lparam.0 as *const DRAWITEMSTRUCT);
        let _saved = SavedControlDc::new(item.hDC);
        if matches!(
            item.CtlID as usize,
            ID_THEME_COMBO | ID_IDLE_COMBO | ID_WAKE_SENSITIVITY
        ) {
            if let Some(state) = app_state_mut().as_ref() {
                let dark = is_dark_theme(&state.settings.theme);
                paint_control_background(item.hwndItem, item.hDC, &item.rcItem, dark);
                let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
                let background = if selected {
                    0x00b8_642b
                } else {
                    card_background(dark)
                };
                let _ = SetDCBrushColor(item.hDC, COLORREF(background));
                let _ = windows::Win32::Graphics::Gdi::FillRect(
                    item.hDC,
                    &item.rcItem,
                    windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(DC_BRUSH).0),
                );
                let foreground = if high_contrast_enabled() {
                    GetSysColor(COLOR_WINDOWTEXT)
                } else if dark || selected {
                    0x00f5_f5f5
                } else {
                    0x0024_2424
                };
                let _ = SetTextColor(item.hDC, COLORREF(foreground));
                let _ = SetBkMode(item.hDC, TRANSPARENT);
                let _ = SelectObject(item.hDC, state.fonts.body);
                let mut text = [0u16; 256];
                let index = if item.itemID == u32::MAX {
                    SendMessageW(item.hwndItem, 0x0147, WPARAM(0), LPARAM(0)).0
                } else {
                    item.itemID as isize
                };
                let length = SendMessageW(
                    item.hwndItem,
                    0x0148,
                    WPARAM(index as usize),
                    LPARAM(text.as_mut_ptr() as isize),
                )
                .0
                .clamp(0, 255) as usize;
                let mut rect = item.rcItem;
                rect.left += scale_px(10, windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd));
                let _ = DrawTextW(
                    item.hDC,
                    &mut text[..length],
                    &mut rect,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
            return LRESULT(1);
        }
        if is_owner_draw_button_id(item.CtlID as usize) {
            let state = app_state_mut();
            let dark = state
                .as_ref()
                .map(|state| is_dark_theme(&state.settings.theme))
                .unwrap_or(true);
            let contrast = high_contrast_colors();
            let disabled = item.itemState.0 & ODS_DISABLED.0 != 0;
            paint_control_background(item.hwndItem, item.hDC, &item.rcItem, dark);
            if renderer::draw_button_surface(
                item.hDC,
                item.rcItem,
                dark,
                contrast,
                item.itemState.0 & ODS_SELECTED.0 != 0,
                disabled,
                item.itemState.0 & ODS_FOCUS.0 != 0,
                windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem),
            )
            .is_err()
            {
                let background = if contrast.is_some() {
                    GetSysColor(COLOR_WINDOW)
                } else if dark {
                    0x0024_2c3a
                } else {
                    0x00ff_ffff
                };
                let brush = CreateSolidBrush(COLORREF(background));
                let _ = windows::Win32::Graphics::Gdi::FillRect(item.hDC, &item.rcItem, brush);
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(brush);
                if let Some(state) = state.as_mut() {
                    set_text(
                        state.status,
                        "GDI+ button rendering failed; using a solid fallback.",
                    );
                }
            }

            let text_color = if contrast.is_some() {
                GetSysColor(COLOR_WINDOWTEXT)
            } else if disabled {
                0x0088_909d
            } else if dark {
                0x00f5_f5f5
            } else {
                0x001e_1e1e
            };
            let _ = SetTextColor(item.hDC, COLORREF(text_color));
            let _ = SetBkMode(item.hDC, TRANSPARENT);
            let mut text = [0u16; 256];
            let length =
                windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(item.hwndItem, &mut text)
                    .max(0);
            let mut text_rect = item.rcItem;
            let id = item.CtlID as usize;
            let fonts = state.as_ref().map(|state| &state.fonts);
            if let Some(state) = state.as_ref() {
                let _ = SelectObject(
                    item.hDC,
                    if matches!(id, ID_PREFERENCES | ID_ACTIVITY) {
                        state.fonts.heading
                    } else {
                        state.fonts.body
                    },
                );
            }
            let icon = match id {
                ID_BLACKOUT => Some("\u{E708}"),
                ID_PAUSE => Some(if state.as_ref().is_some_and(|state| state.paused) {
                    "\u{E768}"
                } else {
                    "\u{E769}"
                }),
                ID_RESET => Some("\u{E777}"),
                ID_SAVE => Some("\u{E73E}"),
                ID_TIMEOUT_MINUS => Some("\u{E738}"),
                ID_TIMEOUT_PLUS => Some("\u{E710}"),
                ID_SELECT_DISPLAYS => Some("\u{E73A}"),
                ID_CLEAR_DISPLAYS => Some("\u{E777}"),
                ID_REFRESH_DISPLAYS => Some("\u{E72C}"),
                ID_TIMEOUT_PRESETS => Some("..."),
                _ => None,
            };
            if let Some(icon) = icon {
                if let Some(fonts) = fonts {
                    let _ = SelectObject(
                        item.hDC,
                        if id == ID_TIMEOUT_PRESETS {
                            fonts.body
                        } else {
                            fonts.icon
                        },
                    );
                }
                let mut glyph = wide(icon);
                let _ = DrawTextW(
                    item.hDC,
                    &mut glyph[..icon.encode_utf16().count()],
                    &mut text_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                return LRESULT(1);
            }
            if id == ID_PREFERENCES || id == ID_ACTIVITY {
                let expanded = state.as_ref().is_some_and(|state| {
                    if id == ID_PREFERENCES {
                        state.preferences_expanded
                    } else {
                        state.activity_expanded
                    }
                });
                let mut caption = wide(&format!(
                    "{}  {}",
                    if expanded { "\u{2212}" } else { "+" },
                    if id == ID_PREFERENCES {
                        "Preferences"
                    } else {
                        "Activity & updates"
                    }
                ));
                text_rect.left += scale_px(12, windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd));
                let len = caption.len() - 1;
                let _ = DrawTextW(
                    item.hDC,
                    &mut caption[..len],
                    &mut text_rect,
                    DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                return LRESULT(1);
            }
            let _ = DrawTextW(
                item.hDC,
                &mut text[..length as usize],
                &mut text_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            return LRESULT(1);
        }
    }
    if message == WM_CTLCOLORBTN {
        let control_id = GetDlgCtrlID(HWND(lparam.0 as *mut c_void));
        if is_button_id(control_id as usize) {
            let hdc = HDC(wparam.0 as *mut c_void);
            let dark = app_state_mut()
                .as_ref()
                .map(|state| is_dark_theme(&state.settings.theme))
                .unwrap_or(true);
            let color = if high_contrast_enabled() {
                GetSysColor(COLOR_WINDOWTEXT)
            } else if dark {
                0x00f5_f5f5
            } else {
                0x001e_1e1e
            };
            let background = if high_contrast_enabled() {
                GetSysColor(COLOR_WINDOW)
            } else if dark {
                0x0021_1713
            } else {
                0x00fe_fefe
            };
            let _ = SetTextColor(hdc, COLORREF(color));
            let _ = SetBkColor(hdc, COLORREF(background));
            let _ = SetBkMode(hdc, OPAQUE);
            let _ = SetDCBrushColor(hdc, COLORREF(background));
            return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if matches!(
        message,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
    ) {
        let dark = app_state_mut()
            .as_ref()
            .map(|state| is_dark_theme(&state.settings.theme))
            .unwrap_or(true);
        let control_id = GetDlgCtrlID(HWND(lparam.0 as *mut c_void));
        let is_header = control_id == ID_TITLE as i32 || control_id == ID_SUBTITLE as i32;
        let high_contrast = high_contrast_enabled();
        let background = if high_contrast {
            GetSysColor(COLOR_WINDOW)
        } else if is_header {
            if dark {
                0x001c_1919
            } else {
                0x00f8_f6f5
            }
        } else {
            card_background(dark)
        };
        let text_color = if high_contrast {
            GetSysColor(COLOR_WINDOWTEXT)
        } else if dark {
            0x00f5f5f5
        } else {
            0x001e1e1e
        };
        let hdc = HDC(wparam.0 as *mut c_void);
        let _ = SetTextColor(hdc, COLORREF(text_color));
        let _ = SetBkColor(hdc, COLORREF(background));
        let _ = SetBkMode(hdc, OPAQUE);
        let _ = SetDCBrushColor(hdc, COLORREF(background));
        return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
    }
    if message == WM_PAINT || message == WM_PRINTCLIENT {
        let mut paint = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
        let hdc = if message == WM_PRINTCLIENT {
            HDC(wparam.0 as *mut c_void)
        } else {
            windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut paint)
        };
        let mut rect = RECT::default();
        windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect).ok();
        let state = app_state_mut();
        let dark = state
            .as_ref()
            .is_none_or(|state| is_dark_theme(&state.settings.theme));
        let contrast_colors = high_contrast_colors();
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
        let layout = current_layout(hwnd, dpi);
        let rendered = renderer::render_backdrop(
            hdc,
            rect,
            dark,
            contrast_colors,
            dpi,
            state.as_ref().map(|state| state.scroll_offset).unwrap_or(0),
            &layout.cards,
        );
        if let Err(error) = rendered {
            let background = contrast_colors.map(|colors| colors.0).unwrap_or(if dark {
                0x00140f0c
            } else {
                0x00f9f7f6
            });
            let brush = CreateSolidBrush(COLORREF(background));
            windows::Win32::Graphics::Gdi::FillRect(hdc, &rect, brush);
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(brush);
            diagnostics::write("render.failed", &error.to_string());
        }
        if message == WM_PAINT {
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &paint);
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

unsafe fn fit_window_to_work_area(hwnd: HWND) {
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info = windows::Win32::Graphics::Gdi::MONITORINFO {
        cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut bounds = RECT::default();
    if GetMonitorInfoW(monitor, &mut info).as_bool() && GetWindowRect(hwnd, &mut bounds).is_ok() {
        let width = (bounds.right - bounds.left).min(info.rcWork.right - info.rcWork.left);
        let height = (bounds.bottom - bounds.top).min(info.rcWork.bottom - info.rcWork.top);
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            bounds
                .left
                .clamp(info.rcWork.left, info.rcWork.right - width),
            bounds
                .top
                .clamp(info.rcWork.top, info.rcWork.bottom - height),
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

unsafe extern "system" fn blackout_window_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if !BLACKOUT_ACTIVE.load(Ordering::Acquire) || child != 0 {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND => {}
        EVENT_OBJECT_SHOW
        | EVENT_OBJECT_LOCATIONCHANGE
        | EVENT_OBJECT_CLOAKED
        | EVENT_OBJECT_UNCLOAKED
            if object == 0 && !hwnd.is_invalid() && GetAncestor(hwnd, GA_ROOT) == hwnd => {}
        // Desktop/client reorder events also report changes to top-level Z-order.
        EVENT_OBJECT_REORDER if object == 0 || object == -4 => {}
        _ => return,
    }
    if !BLACKOUT_RESTACK_PENDING.swap(true, Ordering::AcqRel) {
        let target = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
        if PostMessageW(target, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0)).is_err() {
            BLACKOUT_RESTACK_PENDING.store(false, Ordering::Release);
        }
    }
}

unsafe fn start_blackout_zorder_guard(state: &mut AppState) {
    BLACKOUT_RESTACK_PENDING.store(false, Ordering::Release);
    for (slot, (first, last)) in state.blackout_zorder_hooks.iter_mut().zip([
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ]) {
        *slot = SetWinEventHook(
            first,
            last,
            None,
            Some(blackout_window_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if slot.is_invalid() {
            diagnostics::write(
                "blackout.zorder-hook-failed",
                "Using the existing countdown tick for coverage recovery.",
            );
        }
    }
}

unsafe fn stop_blackout_zorder_guard(state: &mut AppState) {
    crate::notification_banners::restore(&mut state.hidden_notification_banners, true);
    for hook in &mut state.blackout_zorder_hooks {
        if !hook.is_invalid() {
            let _ = UnhookWinEvent(*hook);
            *hook = HWINEVENTHOOK::default();
        }
    }
    BLACKOUT_RESTACK_PENDING.store(false, Ordering::Release);
    let _ = PostMessageW(state.hwnd, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
}

struct BlackoutZOrderCheck {
    order: BlackoutZOrder,
    allow_banners: bool,
}

unsafe fn is_notification_banner(hwnd: HWND, bounds: ScreenRect) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindowLongPtrW, GWL_EXSTYLE, GWL_STYLE,
    };
    let mut class = [0u16; 64];
    let length = GetClassNameW(hwnd, &mut class) as usize;
    let class = String::from_utf16_lossy(&class[..length]);
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let extended_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if style & WS_POPUP.0 == 0 || extended_style & 0x88 != 0x88 {
        return false;
    }
    let mut display = windows::Win32::Graphics::Gdi::MONITORINFO {
        cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(
        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
        &mut display,
    )
    .as_bool()
    {
        return false;
    }
    let rect = display.rcMonitor;
    is_notification_popup(
        &class,
        style,
        extended_style,
        bounds,
        ScreenRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
    )
}

unsafe extern "system" fn check_blackout_zorder(hwnd: HWND, context: LPARAM) -> BOOL {
    let check = &mut *(context.0 as *mut BlackoutZOrderCheck);
    if check
        .order
        .pending
        .iter()
        .any(|(handle, _)| *handle == hwnd.0 as isize)
    {
        return BOOL::from(check.order.observe(hwnd.0 as isize, None, false));
    }
    let mut bounds = RECT::default();
    let bounds = (IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut bounds).is_ok())
        .then_some(ScreenRect {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        });
    let banner =
        check.allow_banners && bounds.is_some_and(|bounds| is_notification_banner(hwnd, bounds));
    BOOL::from(check.order.observe(hwnd.0 as isize, bounds, banner))
}

unsafe fn ensure_blackout_above_other_windows() {
    if !suppress_notification_banners() {
        crate::notification_banners::release_client();
    }
    if !BLACKOUT_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let Some(overlays) = OVERLAYS.get() else {
        return;
    };
    let panels = overlays.lock().unwrap().clone();
    let mut check = BlackoutZOrderCheck {
        order: BlackoutZOrder {
            pending: panels
                .iter()
                .filter_map(|handle| {
                    let hwnd = HWND(*handle as *mut c_void);
                    let mut bounds = RECT::default();
                    (IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut bounds).is_ok())
                        .then_some((
                            *handle,
                            ScreenRect {
                                left: bounds.left,
                                top: bounds.top,
                                right: bounds.right,
                                bottom: bounds.bottom,
                            },
                        ))
                })
                .collect(),
            obscured: false,
            banners: Vec::new(),
        },
        allow_banners: app_state_mut()
            .as_ref()
            .is_some_and(|state| state.settings.show_notification_banners),
    };
    if check.order.pending.is_empty() {
        return;
    }
    let panel_bounds: Vec<_> = check.order.pending.iter().map(|(_, rect)| *rect).collect();
    // Explorer can show its taskbar again while the screen is black.
    crate::taskbar::hide(&panel_bounds);
    let _ = EnumWindows(
        Some(check_blackout_zorder),
        LPARAM((&mut check as *mut BlackoutZOrderCheck) as isize),
    );
    if check.order.obscured {
        for handle in panels {
            let _ = SetWindowPos(
                HWND(handle as *mut c_void),
                windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        // Only preserve banners already above blackout, never revive an expired popup below it.
        for handle in check.order.banners.into_iter().rev() {
            let hwnd = HWND(handle as *mut c_void);
            if IsWindowVisible(hwnd).as_bool() {
                let _ = SetWindowPos(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                diagnostics::write("blackout.banner-preserved", "");
            }
        }
        hide_blackout_cursor();
        diagnostics::write("blackout.zorder-restored", "");
    }
    let mut hidden = app_state_mut()
        .as_mut()
        .map(|state| std::mem::take(&mut state.hidden_notification_banners))
        .unwrap_or_default();
    let rescan = if suppress_notification_banners() {
        crate::notification_banners::suppress(&mut hidden, &panel_bounds, || {
            suppress_notification_banners()
        }) == Some(true)
    } else {
        crate::notification_banners::restore(&mut hidden, true);
        false
    };
    if !suppress_notification_banners() {
        crate::notification_banners::restore(&mut hidden, true);
    }
    if let Some(state) = app_state_mut().as_mut() {
        state.hidden_notification_banners.extend(hidden);
    }
    if rescan {
        let target = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
        let _ = PostMessageW(target, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
    }
}

unsafe fn suppress_notification_banners() -> bool {
    BLACKOUT_ACTIVE.load(Ordering::Acquire)
        && app_state_mut()
            .as_ref()
            .is_some_and(|state| !state.settings.show_notification_banners)
}

unsafe fn hide_blackout_cursor() {
    let mut cursor_position = windows::Win32::Foundation::POINT::default();
    if GetCursorPos(&mut cursor_position).is_ok() {
        let under_cursor =
            windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(cursor_position);
        if OVERLAYS.get().is_some_and(|overlays| {
            overlays
                .lock()
                .unwrap()
                .contains(&(under_cursor.0 as isize))
        }) {
            SetCursor(HCURSOR::default());
        }
    }
}

unsafe extern "system" fn overlay_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == windows::Win32::UI::WindowsAndMessaging::WM_SETCURSOR {
        SetCursor(HCURSOR::default());
        return LRESULT(1);
    }
    if message == WM_NCHITTEST {
        return LRESULT(HTCLIENT as isize);
    }
    if message == WM_CLOSE || message == WM_COMMAND || message == 0x0201 {
        let target = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
        PostMessageW(target, WM_WAKE_BLACKOUT, WPARAM(0), LPARAM(0)).ok();
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

unsafe fn start_blackout(state: &mut AppState) {
    let action = state.settings.screen_action.clone();
    start_blackout_with_action(state, &action);
}

unsafe fn start_blackout_with_action(state: &mut AppState, action: &str) {
    if BLACKOUT_ACTIVE.swap(true, Ordering::AcqRel) {
        return;
    }
    diagnostics::write("blackout.started", &format!("action={action}"));
    let connected = get_connected_monitors();
    let targets = if action == "HardwarePowerOff" {
        connected.iter().collect()
    } else {
        effective_display_selection(&connected, state.settings.selected_display_ids.as_deref())
    };
    let target_bounds: Vec<ScreenRect> = targets.iter().map(|(_, bounds)| *bounds).collect();
    let fullscreen = state
        .settings
        .minimize_fullscreen_after_blackout
        .then(|| fullscreen_window(GetForegroundWindow(), &target_bounds))
        .flatten();
    if action == "HardwarePowerOff" {
        let _ = SendMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        );
    } else {
        crate::taskbar::close_shell_flyout();
        start_blackout_zorder_guard(state);
        for bounds in target_bounds.iter().copied().flat_map(split_panel_bounds) {
            let panel = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                OVERLAY_CLASS,
                w!(""),
                WS_POPUP,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                None,
                None,
                GetModuleHandleW(None).unwrap_or_default(),
                None,
            );
            if let Ok(panel) = panel {
                let _ = ShowWindow(panel, SW_SHOW);
                let _ = SetWindowPos(
                    panel,
                    windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                    bounds.left,
                    bounds.top,
                    bounds.width(),
                    bounds.height(),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let Some(overlays) = OVERLAYS.get() {
                    overlays.lock().unwrap().push(panel.0 as isize);
                }
            }
        }
    }
    if action != "HardwarePowerOff" {
        crate::taskbar::hide(&target_bounds);
    }
    BLACKOUT_START.store(now_tick(), Ordering::Release);
    MOUSE_DX.store(0, Ordering::Release);
    MOUSE_DY.store(0, Ordering::Release);
    if let Some(guard) = WAKE_GUARD.get() {
        guard.lock().unwrap().begin(
            now_tick(),
            last_system_input_tick(),
            true,
            &pressed_input_snapshot(),
        );
    }
    if let Err(error) = start_wake_guard_poll(state.hwnd) {
        wake_from_blackout(state);
        set_text(
            state.status,
            &format!("Could not start recovery watchdog: {error}"),
        );
        return;
    }
    state.was_visible_before_blackout = crate::slint_ui::hide();
    let _ = PostMessageW(state.hwnd, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
    // A stationary pointer does not generate WM_SETCURSOR when a panel appears.
    hide_blackout_cursor();
    set_text(
        state.status,
        "BLACKOUT — move mouse or press a key to resume",
    );
    if let Some(window) = fullscreen {
        state.pending_fullscreen = Some(PendingFullscreen {
            window,
            display_ids: targets.into_iter().map(|(id, _)| id.clone()).collect(),
            deadline: Instant::now() + FULLSCREEN_DELAY,
        });
        arm_fullscreen_timer(state, FULLSCREEN_DELAY);
    }
}

unsafe fn wake_from_blackout(state: &mut AppState) {
    if !BLACKOUT_ACTIVE.swap(false, Ordering::AcqRel) {
        return;
    }
    diagnostics::write("blackout.ended", "");
    cancel_fullscreen_timer(state);
    stop_blackout_zorder_guard(state);
    if let Some(overlays) = OVERLAYS.get() {
        for handle in std::mem::take(&mut *overlays.lock().unwrap()) {
            let _ = DestroyWindow(HWND(handle as *mut c_void));
        }
    }
    if let Some(guard) = WAKE_GUARD.get() {
        guard.lock().unwrap().stop();
    }
    crate::taskbar::restore();
    let _ = mouse_event(MOUSEEVENTF_MOVE, 0, 1, 0, 0);
    mouse_event(MOUSEEVENTF_MOVE, 0, -1, 0, 0);
    restore_fullscreen_window(state);
    state.last_wake = now_tick();
    reset_idle_baseline();
    if state.was_visible_before_blackout {
        crate::slint_ui::show();
    }
    set_text(state.status, "ACTIVE");
}

unsafe fn update_activity_summary(state: &AppState) {
    let teams = if !state.settings.teams_detection_enabled {
        "off".to_owned()
    } else if state.activity.teams_statuses.is_empty() {
        if state.activity.teams_running {
            "available"
        } else {
            "not detected"
        }
        .to_owned()
    } else {
        state.activity.teams_statuses.join(", ")
    };
    let media = if state.settings.media_playback_detection_enabled {
        state.activity.media_source.as_deref().unwrap_or("inactive")
    } else {
        "off"
    };
    set_text(
        GetDlgItem(state.hwnd, ID_ACTIVITY_STATUS as i32).unwrap_or_default(),
        &format!("Teams: {teams}\nMedia: {media}"),
    );
}

unsafe fn update_countdown() {
    let state_ptr = app_state_mut();
    if state_ptr.is_null() {
        return;
    }
    let state = &mut *state_ptr;
    if BLACKOUT_ACTIVE.load(Ordering::Acquire)
        && state
            .blackout_zorder_hooks
            .iter()
            .any(|hook| hook.is_invalid())
    {
        let _ = PostMessageW(state.hwnd, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
    }
    if state.paused && !BLACKOUT_ACTIVE.load(Ordering::Acquire) {
        set_text(state.status, "Timer paused");
        return;
    }
    if !state.paused && !BLACKOUT_ACTIVE.load(Ordering::Acquire) {
        let blocking_teams_status = state
            .settings
            .teams_prevent_statuses
            .iter()
            .find(|status| state.activity.teams_statuses.contains(status));
        if let Some(status) =
            blocking_teams_status.filter(|_| state.settings.teams_detection_enabled)
        {
            reset_idle_baseline();
            set_text(
                state.countdown,
                &format!("{:02}:00", state.settings.timeout_minutes),
            );
            set_text(state.status, &format!("Paused by Teams: {status}"));
            return;
        }
        if state.settings.media_playback_detection_enabled {
            if let Some(source) = state.activity.media_source.as_deref() {
                reset_idle_baseline();
                set_text(
                    state.countdown,
                    &format!("{:02}:00", state.settings.timeout_minutes),
                );
                set_text(state.status, &format!("Paused for media: {source}"));
                return;
            }
        }
    }
    // Read before now_tick so fresh input can never appear to be in the future.
    let session_input_tick = state.session_activity.observe(last_system_input_tick());
    let idle = inactivity_ms(
        now_tick(),
        LAST_KEY_TICK.load(Ordering::Acquire),
        LAST_MOUSE_TICK.load(Ordering::Acquire),
        state.settings.idle_mode == "KeyboardAndMouse",
        CONTROLLER_HAS_ACTIVITY
            .load(Ordering::Acquire)
            .then(|| CONTROLLER_LAST_ACTIVITY.load(Ordering::Acquire)),
        session_input_tick,
    );
    let target = state.settings.timeout_minutes.saturating_mul(60_000);
    let remaining = target.saturating_sub(idle);
    let remaining_seconds = remaining.div_ceil(1_000);
    let status = if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
        "BLACKOUT — move mouse or press a key to resume".to_owned()
    } else if state.paused {
        "PAUSED".to_owned()
    } else {
        format!(
            "Idle {}:{:02} · Target {} min · {} controllers",
            idle / 60_000,
            (idle / 1_000) % 60,
            state.settings.timeout_minutes,
            CONTROLLER_CONNECTED_COUNT.load(Ordering::Acquire)
        )
    };
    set_text(
        state.countdown,
        &format!(
            "{:02}:{:02}",
            remaining_seconds / 60,
            remaining_seconds % 60
        ),
    );
    if !state.paused
        && !BLACKOUT_ACTIVE.load(Ordering::Acquire)
        && idle >= target
        && now_tick().wrapping_sub(state.last_wake) >= 5_000
    {
        start_blackout(state);
    } else {
        set_text(state.status, &status);
    }
}

unsafe fn save_timeout(state: &mut AppState) {
    let mut buffer = [0u16; 32];
    let count = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(state.timeout, &mut buffer);
    let parsed = String::from_utf16_lossy(&buffer[..count.max(0) as usize])
        .parse::<u32>()
        .ok()
        .filter(|value| (1..=180).contains(value));
    match parsed {
        Some(value) => {
            state.settings.timeout_minutes = value;
            match state.settings.save_to(&local_app_data_path()) {
                Ok(()) => {
                    reset_idle_baseline();
                    set_text(state.status, "Settings saved.");
                }
                Err(error) => set_text(state.status, &format!("Could not save settings: {error}")),
            }
        }
        None => set_text(state.status, "Enter a timeout from 1 to 180 minutes."),
    }
}

unsafe fn adjust_timeout(state: &mut AppState, delta: i32) {
    let mut buffer = [0u16; 32];
    let count = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(state.timeout, &mut buffer);
    let adjusted = adjusted_timeout(
        &String::from_utf16_lossy(&buffer[..count.max(0) as usize]),
        state.settings.timeout_minutes,
        delta,
    );
    set_text(state.timeout, &adjusted.to_string());
    save_timeout(state);
}

fn adjusted_timeout(text: &str, fallback: u32, delta: i32) -> u32 {
    text.parse::<i64>()
        .unwrap_or(fallback as i64)
        .saturating_add(delta as i64)
        .clamp(1, 180) as u32
}

#[cfg(test)]
mod ui_tests {
    use super::adjusted_timeout;

    #[test]
    fn timeout_stepper_bounds_large_and_invalid_edits() {
        assert_eq!(adjusted_timeout("180", 6, 1), 180);
        assert_eq!(adjusted_timeout("1", 6, -1), 1);
        assert_eq!(adjusted_timeout("2147483647", 6, 1), 180);
        assert_eq!(adjusted_timeout("9223372036854775807", 6, 1), 180);
        assert_eq!(adjusted_timeout("", 6, -1), 5);
        assert_eq!(adjusted_timeout("bad", 6, 1), 7);
    }

    #[test]
    fn raw_input_removes_redundant_fallback_hooks() {
        use super::*;

        struct InputTestWindow(HWND);
        impl Drop for InputTestWindow {
            fn drop(&mut self) {
                unsafe {
                    uninstall_input_hooks();
                    let _ = DestroyWindow(self.0);
                }
                RAW_INPUT_ACTIVE.store(false, Ordering::Release);
            }
        }

        unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let window = InputTestWindow(
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    instance,
                    None,
                )
                .unwrap(),
            );
            install_input_hooks(instance.into()).unwrap();
            let keyboard = KEYBOARD_HOOK.load(Ordering::Acquire);
            let mouse = MOUSE_HOOK.load(Ordering::Acquire);
            assert_ne!(keyboard, 0);
            assert_ne!(mouse, 0);
            install_input_hooks(instance.into()).unwrap();
            assert_eq!(KEYBOARD_HOOK.load(Ordering::Acquire), keyboard);
            assert_eq!(MOUSE_HOOK.load(Ordering::Acquire), mouse);
            assert!(!register_raw_input(HWND(usize::MAX as *mut c_void)));
            assert_eq!(KEYBOARD_HOOK.load(Ordering::Acquire), keyboard);
            assert_eq!(MOUSE_HOOK.load(Ordering::Acquire), mouse);
            assert!(register_raw_input(window.0));
            assert_eq!(KEYBOARD_HOOK.load(Ordering::Acquire), 0);
            assert_eq!(MOUSE_HOOK.load(Ordering::Acquire), 0);
        }
    }
}

pub(crate) fn restore_input_registration() {
    unsafe {
        let hwnd = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
        if hwnd.is_invalid() {
            return;
        }
        // Raw-input destinations are process-wide; winit registers its own during startup.
        let registered = register_raw_input(hwnd);
        if !registered {
            let fallback =
                GetModuleHandleW(None).and_then(|instance| install_input_hooks(instance.into()));
            let message = match fallback {
                Ok(()) => "Using keyboard/mouse hook fallback.",
                Err(error) => {
                    diagnostics::write("input.fallback-error", &error.to_string());
                    "Keyboard/mouse activity monitoring unavailable."
                }
            };
            if let Some(state) = app_state_mut().as_ref() {
                set_text(state.status, message);
            }
        }
        let mut devices = [RAWINPUTDEVICE::default(); 16];
        let mut count = devices.len() as u32;
        let read = windows::Win32::UI::Input::GetRegisteredRawInputDevices(
            Some(devices.as_mut_ptr()),
            &mut count,
            size_of::<RAWINPUTDEVICE>() as u32,
        );
        let bound = |usage| {
            read != u32::MAX
                && devices.iter().take(read as usize).any(|device| {
                    device.usUsagePage == 1
                        && device.usUsage == usage
                        && device.hwndTarget == hwnd
                        && device.dwFlags.contains(RIDEV_INPUTSINK)
                })
        };
        diagnostics::write(
            "input.routing",
            &format!(
                "keyboard={} mouse={} background={registered} fallback={}",
                bound(6),
                bound(2),
                KEYBOARD_HOOK.load(Ordering::Acquire) != 0
            ),
        );
    }
}

fn register_raw_input(hwnd: HWND) -> bool {
    let devices = [
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RAWINPUTDEVICE_FLAGS(RIDEV_INPUTSINK.0 | RIDEV_DEVNOTIFY.0),
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RAWINPUTDEVICE_FLAGS(RIDEV_INPUTSINK.0 | RIDEV_DEVNOTIFY.0),
            hwndTarget: hwnd,
        },
    ];
    let registered =
        unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32).is_ok() };
    RAW_INPUT_ACTIVE.store(registered, Ordering::Release);
    if registered {
        unsafe { uninstall_input_hooks() };
        ABSOLUTE_MOUSE_POSITIONS.get_or_init(|| Mutex::new(HashMap::new()));
    }
    registered
}

unsafe fn process_raw_input(lparam: LPARAM) {
    let input = HRAWINPUT(lparam.0 as *mut c_void);
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    if GetRawInputData(input, RID_INPUT, None, &mut size, header_size) != 0
        || size < header_size
        || size > 65_536
    {
        return;
    }
    let mut bytes = vec![0u8; size as usize];
    if GetRawInputData(
        input,
        RID_INPUT,
        Some(bytes.as_mut_ptr().cast()),
        &mut size,
        header_size,
    ) != size
    {
        return;
    }

    let header = std::ptr::read_unaligned(bytes.as_ptr().cast::<RAWINPUTHEADER>());
    let body_start = header_size as usize;
    let body_end = header.dwSize as usize;
    if body_end > bytes.len() || body_end < body_start {
        return;
    }
    let body = &bytes[body_start..body_end];
    match header.dwType {
        1 => {
            if parse_raw_keyboard_make(body) == Some(true) {
                let tick = now_tick();
                LAST_KEY_TICK.store(tick, Ordering::Release);
                if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                    if let Some(guard) = WAKE_GUARD.get() {
                        guard.lock().unwrap().note_raw_input(tick);
                    }
                    if tick.wrapping_sub(BLACKOUT_START.load(Ordering::Acquire)) >= 300 {
                        let _ = PostMessageW(
                            HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void),
                            WM_WAKE_BLACKOUT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        }
        0 => {
            let Some(mouse) = parse_raw_mouse(body) else {
                return;
            };
            if mouse.attributes_changed() {
                if let Some(positions) = ABSOLUTE_MOUSE_POSITIONS.get() {
                    positions.lock().unwrap().clear();
                }
                return;
            }
            let (dx, dy) = if mouse.is_absolute() {
                absolute_mouse_delta(header.hDevice.0 as isize, mouse)
            } else {
                (mouse.delta_x, mouse.delta_y)
            };
            let button_or_wheel = mouse.has_button_or_wheel();
            if dx == 0 && dy == 0 && !button_or_wheel {
                return;
            }
            let tick = now_tick();
            LAST_MOUSE_TICK.store(tick, Ordering::Release);
            if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                if let Some(guard) = WAKE_GUARD.get() {
                    guard.lock().unwrap().note_raw_input(tick);
                }
                MOUSE_DX.fetch_add(dx, Ordering::AcqRel);
                MOUSE_DY.fetch_add(dy, Ordering::AcqRel);
                if tick.wrapping_sub(BLACKOUT_START.load(Ordering::Acquire)) >= 1_500 {
                    let sensitivity = WAKE_SENSITIVITY.load(Ordering::Acquire).max(4) as u32;
                    if button_or_wheel
                        || MOUSE_DX.load(Ordering::Acquire).unsigned_abs() >= sensitivity
                        || MOUSE_DY.load(Ordering::Acquire).unsigned_abs() >= sensitivity
                    {
                        let _ = PostMessageW(
                            HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void),
                            WM_WAKE_BLACKOUT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

fn absolute_mouse_delta(device: isize, mouse: oled_saver::core::RawMouseInput) -> (i32, i32) {
    let (left, top, width, height) = unsafe {
        if mouse.virtual_desktop() {
            (
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_XVIRTUALSCREEN),
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_YVIRTUALSCREEN),
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXVIRTUALSCREEN),
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        } else {
            (
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXSCREEN),
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CYSCREEN),
            )
        }
    };
    if width <= 0 || height <= 0 {
        return (0, 0);
    }
    let current = (
        left + (mouse.delta_x.clamp(0, 65_535) as i64 * width as i64 / 65_535) as i32,
        top + (mouse.delta_y.clamp(0, 65_535) as i64 * height as i64 / 65_535) as i32,
    );
    let Some(positions) = ABSOLUTE_MOUSE_POSITIONS.get() else {
        return (0, 0);
    };
    let mut positions = positions.lock().unwrap();
    positions
        .insert(device, current)
        .map(|previous| (current.0 - previous.0, current.1 - previous.1))
        .unwrap_or((0, 0))
}

unsafe fn install_input_hooks(instance: HINSTANCE) -> windows::core::Result<()> {
    if KEYBOARD_HOOK.load(Ordering::Acquire) != 0 && MOUSE_HOOK.load(Ordering::Acquire) != 0 {
        return Ok(());
    }
    uninstall_input_hooks();
    let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), instance, 0)?;
    let mouse = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), instance, 0) {
        Ok(hook) => hook,
        Err(error) => {
            UnhookWindowsHookEx(keyboard).ok();
            return Err(error);
        }
    };
    KEYBOARD_HOOK.store(keyboard.0 as isize, Ordering::Release);
    MOUSE_HOOK.store(mouse.0 as isize, Ordering::Release);
    Ok(())
}

unsafe fn uninstall_input_hooks() {
    let keyboard = KEYBOARD_HOOK.swap(0, Ordering::AcqRel);
    if keyboard != 0 {
        let _ = UnhookWindowsHookEx(HHOOK(keyboard as *mut c_void));
    }
    let mouse = MOUSE_HOOK.swap(0, Ordering::AcqRel);
    if mouse != 0 {
        let _ = UnhookWindowsHookEx(HHOOK(mouse as *mut c_void));
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0
        && !RAW_INPUT_ACTIVE.load(Ordering::Acquire)
        && KEYDOWN_MESSAGES.contains(&(wparam.0 as u32))
    {
        let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if key.flags.0 & (LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED) == 0 {
            let tick = now_tick();
            LAST_KEY_TICK.store(tick, Ordering::Release);
            if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                if let Some(guard) = WAKE_GUARD.get() {
                    guard.lock().unwrap().note_raw_input(tick);
                }
            }
            if BLACKOUT_ACTIVE.load(Ordering::Acquire)
                && tick.wrapping_sub(BLACKOUT_START.load(Ordering::Acquire)) >= 300
            {
                let hwnd = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
                let _ = PostMessageW(hwnd, WM_WAKE_BLACKOUT, WPARAM(0), LPARAM(0));
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !RAW_INPUT_ACTIVE.load(Ordering::Acquire) {
        let msg = wparam.0 as u32;
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let physical_input = info.flags & LLMHF_INJECTED == 0;
        if physical_input && (msg == WM_MOUSEMOVE || BUTTON_MESSAGES.contains(&msg)) {
            let tick = now_tick();
            LAST_MOUSE_TICK.store(tick, Ordering::Release);
            if BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                if let Some(guard) = WAKE_GUARD.get() {
                    guard.lock().unwrap().note_raw_input(tick);
                }
            }
        }
        if msg == WM_MOUSEMOVE && physical_input {
            let previous_x = MOUSE_X.swap(info.pt.x, Ordering::AcqRel);
            let previous_y = MOUSE_Y.swap(info.pt.y, Ordering::AcqRel);
            let dx = info.pt.x.saturating_sub(previous_x);
            let dy = info.pt.y.saturating_sub(previous_y);
            MOUSE_DX.fetch_add(dx, Ordering::AcqRel);
            MOUSE_DY.fetch_add(dy, Ordering::AcqRel);
        }
        let tick = now_tick();
        if BLACKOUT_ACTIVE.load(Ordering::Acquire)
            && tick.wrapping_sub(BLACKOUT_START.load(Ordering::Acquire)) >= 1_500
        {
            let sensitivity = WAKE_SENSITIVITY.load(Ordering::Acquire).max(4);
            let button = BUTTON_MESSAGES.contains(&msg) && physical_input;
            if button
                || MOUSE_DX.load(Ordering::Acquire).unsigned_abs() >= sensitivity as u32
                || MOUSE_DY.load(Ordering::Acquire).unsigned_abs() >= sensitivity as u32
            {
                let hwnd = HWND(APP_WINDOW.load(Ordering::Acquire) as *mut c_void);
                let _ = PostMessageW(hwnd, WM_WAKE_BLACKOUT, WPARAM(0), LPARAM(0));
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn enumerate_monitor(
    _monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let output = &mut *(data.0 as *mut Vec<(String, ScreenRect)>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(_monitor, &mut info.monitorInfo).as_bool() {
        let end = info
            .szDevice
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(info.szDevice.len());
        let id = String::from_utf16_lossy(&info.szDevice[..end]);
        output.push((
            id,
            ScreenRect {
                left: info.monitorInfo.rcMonitor.left,
                top: info.monitorInfo.rcMonitor.top,
                right: info.monitorInfo.rcMonitor.right,
                bottom: info.monitorInfo.rcMonitor.bottom,
            },
        ));
    }
    BOOL(1)
}

fn get_connected_monitors() -> Vec<(String, ScreenRect)> {
    let mut output = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enumerate_monitor),
            LPARAM((&mut output as *mut Vec<(String, ScreenRect)>) as isize),
        );
    }
    output
}

unsafe fn fullscreen_window(hwnd: HWND, displays: &[ScreenRect]) -> Option<FullscreenWindow> {
    let mut process_id = 0;
    let thread_id = windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
        hwnd,
        Some(&mut process_id),
    );
    if hwnd.is_invalid()
        || thread_id == 0
        || process_id == windows::Win32::System::Threading::GetCurrentProcessId()
        || hwnd == GetShellWindow()
        || !IsWindowVisible(hwnd).as_bool()
        || IsIconic(hwnd).as_bool()
        || GetAncestor(hwnd, GA_ROOT) != hwnd
    {
        return None;
    }
    let style = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWL_STYLE,
    ) as u32;
    if style & (windows::Win32::UI::WindowsAndMessaging::WS_CAPTION.0 | WS_CHILD.0) != 0 {
        return None;
    }
    let mut class = [0u16; 128];
    let length = windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut class);
    if matches!(
        String::from_utf16_lossy(&class[..length.max(0) as usize]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return None;
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return None;
    }
    let bounds = ScreenRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    oled_saver::core::covers_selected_display(bounds, displays).then_some(FullscreenWindow {
        hwnd,
        process_id,
        thread_id,
    })
}

unsafe fn same_fullscreen_window(window: FullscreenWindow) -> bool {
    let mut process_id = 0;
    let thread_id = windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
        window.hwnd,
        Some(&mut process_id),
    );
    thread_id != 0 && thread_id == window.thread_id && process_id == window.process_id
}

unsafe fn cancel_fullscreen_timer(state: &mut AppState) {
    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(state.hwnd, FULLSCREEN_TIMER_ID);
    state.pending_fullscreen = None;
}

unsafe fn arm_fullscreen_timer(state: &mut AppState, delay: Duration) {
    if windows::Win32::UI::WindowsAndMessaging::SetTimer(
        state.hwnd,
        FULLSCREEN_TIMER_ID,
        delay.as_millis().max(1) as u32,
        None,
    ) == 0
    {
        state.pending_fullscreen = None;
        diagnostics::write("blackout.fullscreen-timer-failed", "");
    }
}

unsafe fn minimize_pending_fullscreen(state: &mut AppState) {
    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(state.hwnd, FULLSCREEN_TIMER_ID);
    let Some(pending) = state.pending_fullscreen.take() else {
        return;
    };
    if !BLACKOUT_ACTIVE.load(Ordering::Acquire)
        || !state.settings.minimize_fullscreen_after_blackout
    {
        return;
    }
    // KillTimer does not remove queued messages; an old tick must not shorten a new blackout.
    if let Some(remaining) = pending.deadline.checked_duration_since(Instant::now()) {
        state.pending_fullscreen = Some(pending);
        arm_fullscreen_timer(state, remaining + Duration::from_millis(1));
        return;
    }
    let displays: Vec<ScreenRect> = get_connected_monitors()
        .into_iter()
        .filter(|(id, _)| pending.display_ids.contains(id))
        .map(|(_, bounds)| bounds)
        .collect();
    if same_fullscreen_window(pending.window)
        && fullscreen_window(pending.window.hwnd, &displays).is_some()
        && ShowWindowAsync(pending.window.hwnd, SW_MINIMIZE).as_bool()
    {
        state.minimized_fullscreen = Some(pending.window);
        diagnostics::write("blackout.fullscreen-minimized", "delay_seconds=60");
        let _ = PostMessageW(state.hwnd, WM_RESTACK_BLACKOUT, WPARAM(0), LPARAM(0));
    }
}

unsafe fn restore_fullscreen_window(state: &mut AppState) {
    if let Some(window) = state
        .minimized_fullscreen
        .take()
        .filter(|window| same_fullscreen_window(*window))
    {
        // Queue restore even if the earlier asynchronous minimize has not completed yet.
        let _ = ShowWindowAsync(window.hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(window.hwnd);
    }
}

fn restore_existing_window() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(APP_CLASS, PCWSTR::null()) {
            let message = RegisterWindowMessageW(STARTUP_MESSAGE_NAME);
            let _ = PostMessageW(hwnd, message, WPARAM(0), LPARAM(0));
        } else {
            let message = RegisterWindowMessageW(STARTUP_MESSAGE_NAME);
            if message != 0 {
                let _ = PostMessageW(HWND_BROADCAST, message, WPARAM(0), LPARAM(0));
            }
        }
    }
}

unsafe fn cleanup() {
    BLACKOUT_ACTIVE.store(false, Ordering::Release);
    if let Some(state) = app_state_mut().as_mut() {
        cancel_fullscreen_timer(state);
        restore_fullscreen_window(state);
        stop_blackout_zorder_guard(state);
    }
    crate::taskbar::restore();
    renderer::clear_cache();
    uninstall_input_hooks();
    if let Some(overlays) = OVERLAYS.get() {
        for handle in std::mem::take(&mut *overlays.lock().unwrap()) {
            let _ = DestroyWindow(HWND(handle as *mut c_void));
        }
    }
    let _ = BLACKOUT_ACTIVE.swap(false, Ordering::AcqRel);
    if !APP_STATE.is_null() {
        unregister_tray_icon(&mut *APP_STATE);
        if !(*APP_STATE).window_icon_large.is_invalid() {
            let _ = DestroyIcon((*APP_STATE).window_icon_large);
        }
        if !(*APP_STATE).window_icon_small.is_invalid() {
            let _ = DestroyIcon((*APP_STATE).window_icon_small);
        }
        drop(Box::from_raw(APP_STATE));
        APP_STATE = null_mut();
    }
    APP_WINDOW.store(0, Ordering::Release);
    crate::notification_banners::release_client();
}

fn local_app_data_path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn app_state_mut() -> *mut AppState {
    unsafe { APP_STATE }
}

fn reset_idle_baseline() {
    let tick = now_tick();
    LAST_KEY_TICK.store(tick, Ordering::Release);
    LAST_MOUSE_TICK.store(tick, Ordering::Release);
}

fn poll_controllers() {
    let mut connected = 0;
    let mut active = false;
    for index in 0..4 {
        let mut state = XINPUT_STATE::default();
        if unsafe { XInputGetState(index, &mut state) } != 0 {
            continue;
        }
        connected += 1;
        let pad = state.Gamepad;
        active |= controller_has_input(
            pad.wButtons.0,
            pad.bLeftTrigger,
            pad.bRightTrigger,
            pad.sThumbLX,
            pad.sThumbLY,
            pad.sThumbRX,
            pad.sThumbRY,
        );
    }
    CONTROLLER_CONNECTED_COUNT.store(connected, Ordering::Release);
    CONTROLLER_ACTIVE.store(active, Ordering::Release);
    if active {
        CONTROLLER_HAS_ACTIVITY.store(true, Ordering::Release);
        CONTROLLER_LAST_ACTIVITY.store(now_tick(), Ordering::Release);
    }
}

fn controller_poll_interval_ms() -> u32 {
    if CONTROLLER_CONNECTED_COUNT.load(Ordering::Acquire) > 0 {
        CONTROLLER_POLL_ACTIVE_MS
    } else {
        CONTROLLER_POLL_IDLE_MS
    }
}

fn start_wake_guard_poll(hwnd: HWND) -> std::io::Result<()> {
    let guard = WAKE_GUARD
        .get()
        .expect("wake guard is initialized before blackout");
    let hwnd = hwnd.0 as isize;
    std::thread::Builder::new()
        .name("oled-wake-recovery".into())
        .spawn(move || {
            while BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if !BLACKOUT_ACTIVE.load(Ordering::Acquire) {
                    break;
                }
                poll_controllers();
                let pressed = pressed_input_snapshot();
                let decision = guard.lock().unwrap().check_polled_input(
                    now_tick(),
                    last_system_input_tick(),
                    &pressed,
                    CONTROLLER_ACTIVE.load(Ordering::Acquire)
                        && now_tick()
                            .wrapping_sub(CONTROLLER_LAST_ACTIVITY.load(Ordering::Acquire))
                            < 250,
                );
                match decision {
                    WakeDecision::None => {}
                    WakeDecision::Request(WakeReason::Escape)
                    | WakeDecision::Request(WakeReason::Controller)
                    | WakeDecision::Request(WakeReason::ConfirmedWindowsInput) => {
                        if unsafe {
                            windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                HWND(hwnd as *mut c_void),
                                WM_WAKE_BLACKOUT,
                                WPARAM(0),
                                LPARAM(0),
                            )
                        }
                        .is_err()
                        {
                            crate::taskbar::restore();
                            std::process::exit(1);
                        }
                    }
                    WakeDecision::ExitUnresponsiveUi => {
                        crate::taskbar::restore();
                        std::process::exit(1)
                    }
                }
            }
        })
        .map(|_| ())
}

fn now_tick() -> u32 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
}

fn last_system_input_tick() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info).as_bool() } {
        info.dwTime
    } else {
        0
    }
}

fn pressed_input_snapshot() -> Vec<bool> {
    (0..255)
        .map(|key| unsafe { GetAsyncKeyState(key) as u16 & 0x8000 != 0 })
        .collect()
}

fn child_id(id: usize) -> windows::Win32::UI::WindowsAndMessaging::HMENU {
    windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut c_void)
}

unsafe fn set_text(hwnd: HWND, value: &str) {
    if hwnd.is_invalid() {
        return;
    }
    let text = wide(value);
    let current_length =
        windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd).max(0) as usize;
    let mut current = vec![0u16; current_length + 1];
    let copied =
        windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut current).max(0) as usize;
    if current[..copied] == text[..text.len().saturating_sub(1)] {
        return;
    }
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(hwnd, PCWSTR(text.as_ptr()));
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
