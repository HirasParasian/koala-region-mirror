use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect,
    InvalidateRect, SetBkMode, SetTextColor, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER,
    HBRUSH, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, GetClassNameW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, LoadCursorW,
    PostMessageW, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    GWLP_USERDATA, GWL_EXSTYLE, HWND_TOPMOST, IDC_CROSS, LWA_ALPHA, LWA_COLORKEY,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOW, WM_APP, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::dwm::is_window_cloaked;

pub const WM_APP_REGION_SELECTED: u32 = WM_APP + 10;
pub const WM_APP_REGION_CANCELLED: u32 = WM_APP + 11;

const OVERLAY_CLASS: PCWSTR = w!("KoalaRegionMirrorOverlay");
const KEY_COLOR: COLORREF = COLORREF(0x00030201); // RGB(1, 2, 3)

#[derive(Clone, Copy, Debug)]
pub struct SelectedRegion {
    pub target_hwnd: HWND,
    pub src_rect: RECT,
    pub screen_rect: RECT,
}

struct OverlayState {
    notify_hwnd: HWND,
    ignore_hwnd: HWND,
    virtual_origin: POINT,
    dragging: bool,
    start_pt: POINT,
    current_pt: POINT,
    result: Option<SelectedRegion>,
}

thread_local! {
    static LAST_SELECTION: RefCell<Option<SelectedRegion>> = const { RefCell::new(None) };
}

pub fn take_last_selection() -> Option<SelectedRegion> {
    LAST_SELECTION.with(|cell| cell.borrow_mut().take())
}

pub fn show_region_selector(notify_hwnd: HWND, ignore_hwnd: HWND) -> windows::core::Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(overlay_wnd_proc),
        hInstance: hinstance.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_CROSS)? },
        lpszClassName: OVERLAY_CLASS,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };

    let state = Box::new(OverlayState {
        notify_hwnd,
        ignore_hwnd,
        virtual_origin: POINT { x: vx, y: vy },
        dragging: false,
        start_pt: POINT::default(),
        current_pt: POINT::default(),
        result: None,
    });

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            OVERLAY_CLASS,
            w!("Koala Region Selector"),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            hinstance,
            Some(Box::into_raw(state) as *const _),
        )?
    };

    unsafe {
        // Dim background while making KEY_COLOR 100% transparent for the selection cutout.
        let _ = SetLayeredWindowAttributes(hwnd, KEY_COLOR, 130, LWA_COLORKEY | LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, vx, vy, vw, vh, SWP_NOACTIVATE);
    }

    Ok(hwnd)
}

fn normalized_rect(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

fn point_from_lparam(lparam: LPARAM) -> POINT {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    POINT { x, y }
}

struct EnumTargetData {
    center: POINT,
    overlay_hwnd: HWND,
    ignore_hwnd: HWND,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
    let data = &mut *(lparam.0 as *mut EnumTargetData);
    if hwnd == data.overlay_hwnd || hwnd == data.ignore_hwnd {
        return true.into();
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || is_window_cloaked(hwnd) {
        return true.into();
    }

    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return true.into();
    }

    let mut class_buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut class_buf);
    if len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
        if matches!(
            class_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return true.into();
        }
    }

    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return true.into();
    }

    if rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0 {
        return true.into();
    }

    if data.center.x >= rect.left
        && data.center.x <= rect.right
        && data.center.y >= rect.top
        && data.center.y <= rect.bottom
    {
        data.found = Some(hwnd);
        return false.into();
    }

    true.into()
}

fn find_target_window(screen_rect: RECT, overlay_hwnd: HWND, ignore_hwnd: HWND) -> Option<HWND> {
    let center = POINT {
        x: (screen_rect.left + screen_rect.right) / 2,
        y: (screen_rect.top + screen_rect.bottom) / 2,
    };

    let mut data = EnumTargetData {
        center,
        overlay_hwnd,
        ignore_hwnd,
        found: None,
    };

    unsafe {
        let _ = EnumWindows(Some(enum_windows_cb), LPARAM(&mut data as *mut _ as isize));
    }

    data.found
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCCREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            cs.lpCreateParams as isize,
        );
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_LBUTTONDOWN => {
            state.dragging = true;
            state.start_pt = point_from_lparam(lparam);
            state.current_pt = state.start_pt;
            SetCapture(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if state.dragging {
                state.current_pt = point_from_lparam(lparam);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !state.dragging {
                return LRESULT(0);
            }
            state.dragging = false;
            let _ = ReleaseCapture();

            let local_rect = normalized_rect(state.start_pt, state.current_pt);
            let width = local_rect.right - local_rect.left;
            let height = local_rect.bottom - local_rect.top;

            if width < 24 || height < 24 {
                let _ = PostMessageW(state.notify_hwnd, WM_APP_REGION_CANCELLED, WPARAM(0), LPARAM(0));
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }

            let screen_rect = RECT {
                left: local_rect.left + state.virtual_origin.x,
                top: local_rect.top + state.virtual_origin.y,
                right: local_rect.right + state.virtual_origin.x,
                bottom: local_rect.bottom + state.virtual_origin.y,
            };

            let _ = ShowWindow(hwnd, SW_HIDE);

            if let Some(target_hwnd) = find_target_window(screen_rect, hwnd, state.ignore_hwnd) {
                let mut win_rect = RECT::default();
                let _ = GetWindowRect(target_hwnd, &mut win_rect);
                let win_w = (win_rect.right - win_rect.left).max(1);
                let win_h = (win_rect.bottom - win_rect.top).max(1);

                let src_rect = RECT {
                    left: (screen_rect.left - win_rect.left).clamp(0, win_w - 1),
                    top: (screen_rect.top - win_rect.top).clamp(0, win_h - 1),
                    right: (screen_rect.right - win_rect.left).clamp(1, win_w),
                    bottom: (screen_rect.bottom - win_rect.top).clamp(1, win_h),
                };

                if src_rect.right > src_rect.left && src_rect.bottom > src_rect.top {
                    let selection = SelectedRegion {
                        target_hwnd,
                        src_rect,
                        screen_rect,
                    };
                    state.result = Some(selection);
                    LAST_SELECTION.with(|cell| {
                        *cell.borrow_mut() = Some(selection);
                    });
                    let _ = PostMessageW(
                        state.notify_hwnd,
                        WM_APP_REGION_SELECTED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                    let _ = DestroyWindow(hwnd);
                    return LRESULT(0);
                }
            }

            let _ = PostMessageW(state.notify_hwnd, WM_APP_REGION_CANCELLED, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let _ = ReleaseCapture();
            let _ = PostMessageW(state.notify_hwnd, WM_APP_REGION_CANCELLED, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = ReleaseCapture();
                let _ = PostMessageW(
                    state.notify_hwnd,
                    WM_APP_REGION_CANCELLED,
                    WPARAM(0),
                    LPARAM(0),
                );
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            let bg_brush: HBRUSH = CreateSolidBrush(COLORREF(0x0018120F));
            FillRect(hdc, &ps.rcPaint, bg_brush);
            let _ = DeleteObject(bg_brush);

            if state.dragging {
                let sel = normalized_rect(state.start_pt, state.current_pt);
                let cutout_brush = CreateSolidBrush(KEY_COLOR);
                FillRect(hdc, &sel, cutout_brush);
                let _ = DeleteObject(cutout_brush);

                let border_brush = CreateSolidBrush(COLORREF(0x00F8BD38)); // Cyan/Teal border
                let mut outer = sel;
                FrameRect(hdc, &outer, border_brush);
                outer.left += 1;
                outer.top += 1;
                outer.right -= 1;
                outer.bottom -= 1;
                FrameRect(hdc, &outer, border_brush);
                let _ = DeleteObject(border_brush);

                let w = (sel.right - sel.left).abs();
                let h = (sel.bottom - sel.top).abs();
                let mut label_mut: Vec<u16> = format!("{} × {}", w, h).encode_utf16().collect();
                let mut text_rect = RECT {
                    left: sel.left,
                    top: (sel.top - 26).max(8),
                    right: sel.left + 140,
                    bottom: (sel.top - 4).max(30),
                };
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x00FFFFFF));
                let _ = DrawTextW(
                    hdc,
                    &mut label_mut,
                    &mut text_rect,
                    DT_SINGLELINE | DT_NOCLIP,
                );
            } else {
                let mut hint_rect = ps.rcPaint;
                hint_rect.top = 36;
                hint_rect.bottom = 76;
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x00F0F4F8));
                let mut hint: Vec<u16> =
                    "Drag to select a window region to mirror  •  Esc or Right-Click to cancel"
                        .encode_utf16()
                        .collect();
                let _ = DrawTextW(
                    hdc,
                    &mut hint,
                    &mut hint_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let boxed = Box::from_raw(state_ptr);
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(boxed);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
