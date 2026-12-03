use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, SetForegroundWindow,
    TrackPopupMenu, HICON, IDI_APPLICATION, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP,
};

pub const WM_APP_TRAY: u32 = WM_APP + 20;

pub const IDM_SELECT_REGION: usize = 1001;
pub const IDM_HARD_GHOST: usize = 1002;
pub const IDM_AUTO_GHOST: usize = 1003;
pub const IDM_RESET_ASPECT: usize = 1020;
pub const IDM_EXIT: usize = 1099;

pub const IDM_OPACITY_85: usize = 1011;
pub const IDM_OPACITY_65: usize = 1012;
pub const IDM_OPACITY_45: usize = 1013;
pub const IDM_OPACITY_25: usize = 1014;

pub fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(hinst, PCWSTR(1 as *const u16)) {
                return icon;
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub struct TrayIcon {
    hwnd: HWND,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let mut tray = Self { hwnd, added: false };
        tray.add();
        tray
    }

    fn make_nid(&self, tip: &str) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: load_app_icon(),
            ..Default::default()
        };

        let utf16: Vec<u16> = tip.encode_utf16().take(127).collect();
        for (i, ch) in utf16.iter().enumerate() {
            nid.szTip[i] = *ch;
        }
        nid
    }

    fn add(&mut self) {
        let nid = self.make_nid("KoalaRegionMirror (Ctrl+Shift+R: Crop, Ctrl+Shift+G: Ghost)");
        unsafe {
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        }
    }

    pub fn update_tooltip(&self, hard_ghost: bool, auto_ghost: bool) {
        if !self.added {
            return;
        }
        let mode = if hard_ghost {
            "Hard Ghost ON"
        } else if auto_ghost {
            "Auto-Ghost ON"
        } else {
            "Interactive"
        };
        let tip = format!("KoalaRegionMirror [{}]", mode);
        let nid = self.make_nid(&tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn show_menu(
        &self,
        hard_ghost: bool,
        auto_ghost: bool,
        ghost_opacity: u8,
        has_target: bool,
    ) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let Ok(opacity_menu) = CreatePopupMenu() else {
                let _ = DestroyMenu(menu);
                return;
            };

            let _ = AppendMenuW(
                menu,
                MF_STRING,
                IDM_SELECT_REGION,
                w!("Select Region... (Ctrl+Shift+R)"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(
                menu,
                if hard_ghost { MF_CHECKED } else { MF_UNCHECKED } | MF_STRING,
                IDM_HARD_GHOST,
                w!("Hard Ghost Mode (Ctrl+Shift+G)"),
            );
            let _ = AppendMenuW(
                menu,
                if auto_ghost { MF_CHECKED } else { MF_UNCHECKED } | MF_STRING,
                IDM_AUTO_GHOST,
                w!("Auto-Ghost When Cursor Leaves"),
            );

            let presets = [
                (IDM_OPACITY_85, 217u8, w!("85% (Subtle)")),
                (IDM_OPACITY_65, 166u8, w!("65% (Balanced)")),
                (IDM_OPACITY_45, 115u8, w!("45% (Stealth)")),
                (IDM_OPACITY_25, 64u8, w!("25% (Ultra Light)")),
            ];
            for (id, val, label) in presets {
                let flags = if ghost_opacity == val {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                } | MF_STRING;
                let _ = AppendMenuW(opacity_menu, flags, id, label);
            }
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                opacity_menu.0 as usize,
                w!("Ghost Opacity"),
            );

            if has_target {
                let _ = AppendMenuW(menu, MF_STRING, IDM_RESET_ASPECT, w!("Reset Aspect Ratio"));
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, w!("Exit"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = self.make_nid("");
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
    }
}
