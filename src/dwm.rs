use windows::Win32::Foundation::{HWND, RECT, SIZE};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWMWA_CLOAKED,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
    DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// RAII wrapper around a Windows DWM Thumbnail handle.
pub struct DwmThumbnail {
    handle: isize,
}

impl DwmThumbnail {
    /// Registers a DWM thumbnail linking `src` window into `dest` window.
    pub fn register(dest: HWND, src: HWND) -> windows::core::Result<Self> {
        let handle = unsafe { DwmRegisterThumbnail(dest, src)? };
        Ok(Self { handle })
    }

    /// Queries the native source size DWM uses for this thumbnail.
    pub fn query_source_size(&self) -> windows::core::Result<SIZE> {
        unsafe { DwmQueryThumbnailSourceSize(self.handle) }
    }

    /// Updates thumbnail destination rect, optional source crop rect, visibility, and opacity.
    pub fn update(
        &self,
        dest_rect: RECT,
        src_rect: Option<RECT>,
        opacity: u8,
        visible: bool,
    ) -> windows::core::Result<()> {
        let mut flags = DWM_TNP_RECTDESTINATION
            | DWM_TNP_VISIBLE
            | DWM_TNP_OPACITY
            | DWM_TNP_SOURCECLIENTAREAONLY;

        if src_rect.is_some() {
            flags |= DWM_TNP_RECTSOURCE;
        }

        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: flags,
            rcDestination: dest_rect,
            rcSource: src_rect.unwrap_or_default(),
            opacity,
            fVisible: visible.into(),
            fSourceClientAreaOnly: false.into(),
        };

        unsafe { DwmUpdateThumbnailProperties(self.handle, &props) }
    }
}

impl Drop for DwmThumbnail {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.handle);
            }
        }
    }
}

/// Returns the visible window bounds (excluding invisible drop-shadow borders if supported).
pub fn get_window_bounds(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if hr.is_ok() {
        return rect;
    }
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    rect
}

/// Returns true if the window is cloaked by DWM (e.g., hidden UWP/background virtual desktop window).
pub fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    };
    hr.is_ok() && cloaked != 0
}
