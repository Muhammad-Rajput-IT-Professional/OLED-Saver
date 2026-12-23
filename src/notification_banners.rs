use oled_saver::core::ScreenRect;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation2};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    ShowWindowAsync, SW_HIDE, SW_SHOWNOACTIVATE,
};

static SCANNING: AtomicBool = AtomicBool::new(false);
static RESCAN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static AUTOMATION: RefCell<Option<Rc<AutomationSession>>> = const { RefCell::new(None) };
}

struct AutomationSession {
    // Field order releases the client before balancing COM initialization.
    client: IUIAutomation2,
    _com: ComGuard,
}

pub fn release_client() {
    let session = AUTOMATION.with(|cache| cache.borrow_mut().take());
    drop(session);
}

unsafe fn automation_client(
    still_suppressing: &impl Fn() -> bool,
) -> Option<Rc<AutomationSession>> {
    if let Some(session) = AUTOMATION.with(|cache| cache.borrow().clone()) {
        return Some(session);
    }
    let mut status = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    if status == RPC_E_CHANGED_MODE {
        status = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    status.ok().ok()?;
    let com = ComGuard;
    let client: IUIAutomation2 =
        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
    let _ = client.SetConnectionTimeout(100);
    let _ = client.SetTransactionTimeout(100);
    let session = Rc::new(AutomationSession { client, _com: com });
    if still_suppressing() {
        AUTOMATION.with(|cache| *cache.borrow_mut() = Some(session.clone()));
    }
    Some(session)
}

pub struct HiddenBanner {
    handle: isize,
    process: u32,
}

unsafe fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut value as *mut _ as *mut c_void,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && value != 0
}

pub unsafe fn restore(hidden: &mut Vec<HiddenBanner>, all: bool) {
    hidden.retain(|entry| {
        let hwnd = HWND(entry.handle as *mut c_void);
        let mut process = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        if !IsWindow(hwnd).as_bool() || process != entry.process {
            return false;
        }
        if all || cloaked(hwnd) {
            // Restore the host's visibility, not its content: shell-cloaked expired
            // toasts stay cloaked, and the next notification can reuse the host.
            let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
            return false;
        }
        if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        }
        true
    });
}

struct ScanGuard;
impl Drop for ScanGuard {
    fn drop(&mut self) {
        SCANNING.store(false, Ordering::Release);
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

// UI Automation can pump messages. Call without borrowing AppState and recheck
// the blackout policy after each cross-process call.
pub unsafe fn suppress(
    hidden: &mut Vec<HiddenBanner>,
    panels: &[ScreenRect],
    still_suppressing: impl Fn() -> bool,
) -> Option<bool> {
    if SCANNING.swap(true, Ordering::AcqRel) {
        RESCAN.store(true, Ordering::Release);
        return None;
    }
    let _scan = ScanGuard;
    restore(hidden, false);
    let mut candidates = Vec::new();
    let mut previous = HWND::default();
    while let Ok(hwnd) = FindWindowExW(None, previous, w!("Windows.UI.Core.CoreWindow"), None) {
        previous = hwnd;
        let mut bounds = RECT::default();
        if IsWindowVisible(hwnd).as_bool()
            && !cloaked(hwnd)
            && GetWindowRect(hwnd, &mut bounds).is_ok()
            && panels.iter().any(|panel| {
                panel.intersects(ScreenRect {
                    left: bounds.left,
                    top: bounds.top,
                    right: bounds.right,
                    bottom: bounds.bottom,
                })
            })
            && !hidden.iter().any(|entry| entry.handle == hwnd.0 as isize)
        {
            candidates.push(hwnd);
        }
    }
    if !candidates.is_empty() && still_suppressing() {
        if let Some(session) = automation_client(&still_suppressing) {
            let client = &session.client;
            if let Ok(walker) = client.RawViewWalker() {
                for hwnd in candidates {
                    let is_toast = client
                        .ElementFromHandle(hwnd)
                        .and_then(|root| walker.GetFirstChildElement(&root))
                        .and_then(|child| child.CurrentAutomationId())
                        .is_ok_and(|id| id == "ToastCenterScrollViewer");
                    if !still_suppressing() {
                        break;
                    }
                    if is_toast && IsWindowVisible(hwnd).as_bool() && !cloaked(hwnd) {
                        let mut process = 0;
                        GetWindowThreadProcessId(hwnd, Some(&mut process));
                        if ShowWindowAsync(hwnd, SW_HIDE).as_bool() {
                            hidden.push(HiddenBanner {
                                handle: hwnd.0 as isize,
                                process,
                            });
                        }
                    }
                }
            }
        }
    }
    Some(RESCAN.swap(false, Ordering::AcqRel))
}
