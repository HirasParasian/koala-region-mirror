use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, FrameRect, InvalidateRect,
    HBRUSH, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, IsWindow, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CREATESTRUCTW, GWLP_USERDATA, GWL_EXSTYLE, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOPMOST,
    IDC_ARROW, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_NCHITTEST, WM_NCRBUTTONUP, WM_PAINT, WM_RBUTTONUP, WM_SIZE,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

use crate::dwm::DwmThumbnail;
use crate::overlay::{
    show_region_selector, take_last_selection, SelectedRegion, WM_APP_REGION_CANCELLED,
    WM_APP_REGION_SELECTED,
};
use crate::tray::{
    load_app_icon, TrayIcon, IDM_AUTO_GHOST, IDM_EXIT, IDM_HARD_GHOST, IDM_OPACITY_25,
    IDM_OPACITY_45, IDM_OPACITY_65, IDM_OPACITY_85, IDM_RESET_ASPECT, IDM_SELECT_REGION,
    WM_APP_TRAY,
};

const PIP_CLASS: PCWSTR = w!("KoalaRegionMirrorPiP");
const TIMER_GHOST_CHECK: usize = 1;
const HOTKEY_SELECT_REGION: i32 = 1;
const HOTKEY_TOGGLE_GHOST: i32 = 2;
const RESIZE_BORDER: i32 = 8;

struct PipState {
    hwnd: HWND,
    tray: Option<TrayIcon>,
    thumbnail: Option<DwmThumbnail>,
    selection: Option<SelectedRegion>,
    hard_ghost: bool,
    auto_ghost: bool,
    currently_ghost: bool,
    ghost_opacity: u8,
    selecting: bool,
}

impl PipState {
    fn apply_thumbnail_layout(&self) {
        let Some(thumb) = &self.thumbnail else {
            return;
        };
        let Some(sel) = &self.selection else {
            return;
        };

        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }

        let inset = if self.currently_ghost { 0 } else { 1 };
        let dest = RECT {
            left: inset,
            top: inset,
            right: (client.right - inset).max(inset + 1),
            bottom: (client.bottom - inset).max(inset + 1),
        };

        let opacity = if self.currently_ghost {
            self.ghost_opacity
        } else {
            255
        };

        let _ = thumb.update(dest, Some(sel.src_rect), opacity, true);
    }

    fn set_ghost_visual(&mut self, ghost: bool) {
        if self.currently_ghost == ghost {
            return;
        }
        self.currently_ghost = ghost;

        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let new_ex = if ghost {
                ex | WS_EX_TRANSPARENT.0
            } else {
                ex & !WS_EX_TRANSPARENT.0
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new_ex as isize);

            let alpha = if ghost { self.ghost_opacity } else { 255 };
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = InvalidateRect(self.hwnd, None, false);
        }

        self.apply_thumbnail_layout();
    }

    fn start_selection(&mut self) {
        if self.selecting {
            return;
        }
        self.selecting = true;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        if show_region_selector(self.hwnd, self.hwnd).is_err() {
            self.selecting = false;
            if self.thumbnail.is_some() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
        }
    }

    fn apply_selection(&mut self, sel: SelectedRegion) {
        self.thumbnail = None;
        self.selection = Some(sel);

        let src_w = (sel.src_rect.right - sel.src_rect.left).max(120);
        let src_h = (sel.src_rect.bottom - sel.src_rect.top).max(80);

        // Position PiP at the selected screen location (or clamped to reasonable size).
        let x = sel.screen_rect.left;
        let y = sel.screen_rect.top;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                src_w,
                src_h,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }

        match DwmThumbnail::register(self.hwnd, sel.target_hwnd) {
            Ok(thumb) => {
                self.thumbnail = Some(thumb);
                self.currently_ghost = !self.hard_ghost; // force refresh
                self.set_ghost_visual(self.hard_ghost);
                self.apply_thumbnail_layout();
            }
            Err(_) => {
                self.selection = None;
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn reset_aspect_ratio(&self) {
        let Some(sel) = &self.selection else {
            return;
        };
        let src_w = (sel.src_rect.right - sel.src_rect.left).max(1) as f64;
        let src_h = (sel.src_rect.bottom - sel.src_rect.top).max(1) as f64;

        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let cur_w = (wr.right - wr.left).max(120);
        let new_h = ((cur_w as f64) * (src_h / src_w)).round().max(60.0) as i32;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                cur_w,
                new_h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.apply_thumbnail_layout();
    }

    fn update_tray_tooltip(&self) {
        if let Some(tray) = &self.tray {
            tray.update_tooltip(self.hard_ghost, self.auto_ghost);
        }
    }
}

pub fn create_pip_window() -> windows::core::Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(pip_wnd_proc),
        hInstance: hinstance.into(),
        hIcon: load_app_icon(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: PIP_CLASS,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let state = Box::new(PipState {
        hwnd: HWND::default(),
        tray: None,
        thumbnail: None,
        selection: None,
        hard_ghost: false,
        auto_ghost: true,
        currently_ghost: false,
        ghost_opacity: 166, // ~65%
        selecting: false,
    });

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            PIP_CLASS,
            w!("KoalaRegionMirror"),
            WS_POPUP,
            100,
            100,
            400,
            240,
            None,
            None,
            hinstance,
            Some(Box::into_raw(state) as *const _),
        )?
    };

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetTimer(hwnd, TIMER_GHOST_CHECK, 80, None);
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_SELECT_REGION,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            b'R' as u32,
        );
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_TOGGLE_GHOST,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            b'G' as u32,
        );
    }

    // Initialize tray icon and immediately launch region selector on first run.
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PipState };
    if !state_ptr.is_null() {
        let state = unsafe { &mut *state_ptr };
        state.hwnd = hwnd;
        state.tray = Some(TrayIcon::new(hwnd));
        state.update_tray_tooltip();
        state.start_selection();
    }

    Ok(hwnd)
}

unsafe extern "system" fn pip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PipState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_APP_REGION_SELECTED => {
            state.selecting = false;
            if let Some(sel) = take_last_selection() {
                state.apply_selection(sel);
            }
            LRESULT(0)
        }
        WM_APP_REGION_CANCELLED => {
            state.selecting = false;
            if state.thumbnail.is_some() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_SELECT_REGION => state.start_selection(),
                HOTKEY_TOGGLE_GHOST => {
                    state.hard_ghost = !state.hard_ghost;
                    state.set_ghost_visual(state.hard_ghost);
                    state.update_tray_tooltip();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_GHOST_CHECK {
                if let Some(sel) = &state.selection {
                    if !IsWindow(sel.target_hwnd).as_bool() {
                        state.thumbnail = None;
                        state.selection = None;
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        return LRESULT(0);
                    }
                }

                if state.thumbnail.is_some() && !state.selecting {
                    let is_dragging = GetCapture() == hwnd;
                    if !is_dragging {
                        let mut pt = POINT::default();
                        let mut wr = RECT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = GetWindowRect(hwnd, &mut wr);
                        let cursor_inside = pt.x >= wr.left
                            && pt.x <= wr.right
                            && pt.y >= wr.top
                            && pt.y <= wr.bottom;

                        let should_ghost =
                            state.hard_ghost || (state.auto_ghost && !cursor_inside);
                        state.set_ghost_visual(should_ghost);
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            if state.currently_ghost {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);

            let left = x < wr.left + RESIZE_BORDER;
            let right = x >= wr.right - RESIZE_BORDER;
            let top = y < wr.top + RESIZE_BORDER;
            let bottom = y >= wr.bottom - RESIZE_BORDER;

            let hit = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCAPTION,
            };
            LRESULT(hit as isize)
        }
        WM_SIZE => {
            state.apply_thumbnail_layout();
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let step: i32 = if delta > 0 { 15 } else { -15 };
            let next = (state.ghost_opacity as i32 + step).clamp(40, 240) as u8;
            state.ghost_opacity = next;
            if state.currently_ghost {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), next, LWA_ALPHA);
                state.apply_thumbnail_layout();
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            state.reset_aspect_ratio();
            LRESULT(0)
        }
        WM_NCRBUTTONUP | WM_RBUTTONUP => {
            if let Some(tray) = &state.tray {
                tray.show_menu(
                    state.hard_ghost,
                    state.auto_ghost,
                    state.ghost_opacity,
                    state.thumbnail.is_some(),
                );
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
            {
                if let Some(tray) = &state.tray {
                    tray.show_menu(
                        state.hard_ghost,
                        state.auto_ghost,
                        state.ghost_opacity,
                        state.thumbnail.is_some(),
                    );
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                IDM_SELECT_REGION => state.start_selection(),
                IDM_HARD_GHOST => {
                    state.hard_ghost = !state.hard_ghost;
                    state.set_ghost_visual(state.hard_ghost);
                    state.update_tray_tooltip();
                }
                IDM_AUTO_GHOST => {
                    state.auto_ghost = !state.auto_ghost;
                    if !state.auto_ghost && !state.hard_ghost {
                        state.set_ghost_visual(false);
                    }
                    state.update_tray_tooltip();
                }
                IDM_OPACITY_85 => {
                    state.ghost_opacity = 217;
                    state.apply_thumbnail_layout();
                }
                IDM_OPACITY_65 => {
                    state.ghost_opacity = 166;
                    state.apply_thumbnail_layout();
                }
                IDM_OPACITY_45 => {
                    state.ghost_opacity = 115;
                    state.apply_thumbnail_layout();
                }
                IDM_OPACITY_25 => {
                    state.ghost_opacity = 64;
                    state.apply_thumbnail_layout();
                }
                IDM_RESET_ASPECT => state.reset_aspect_ratio(),
                IDM_EXIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);

            let bg_brush: HBRUSH = CreateSolidBrush(COLORREF(0x00141414));
            FillRect(hdc, &client, bg_brush);
            let _ = DeleteObject(bg_brush);

            if !state.currently_ghost {
                let border_brush = CreateSolidBrush(COLORREF(0x00F8BD38));
                FrameRect(hdc, &client, border_brush);
                let _ = DeleteObject(border_brush);
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_GHOST_CHECK);
            let _ = UnregisterHotKey(hwnd, HOTKEY_SELECT_REGION);
            let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_GHOST);
            let boxed = Box::from_raw(state_ptr);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(boxed);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
