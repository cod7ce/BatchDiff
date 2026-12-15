use gpui::{Window, WindowBackgroundAppearance};

const WORKSPACE_BLUR_RADIUS: u32 = 60;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn bd_window_set_blur_radius(ns_view: *mut std::ffi::c_void, radius: u32) -> i32;
    fn bd_set_application_icon(bytes: *const u8, length: usize) -> i32;
}

const ICON_DARK_PNG: &[u8] = include_bytes!("../assets/app-icon-dark.png");
const ICON_LIGHT_PNG: &[u8] = include_bytes!("../assets/app-icon-light.png");

/// Dynamically update the running macOS Dock & ⌘Tab icon to match the active
/// Dark (Scheme A) or Light (Scheme D) theme mode.
pub fn apply_app_icon(dark: bool) {
    #[cfg(target_os = "macos")]
    {
        let bytes = if dark { ICON_DARK_PNG } else { ICON_LIGHT_PNG };
        unsafe {
            let _ = bd_set_application_icon(bytes.as_ptr(), bytes.len());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = dark;
}

/// Apply native macOS frosted glass vibrancy (`Transparent` + 60pt backdrop blur)
/// or crisp opaque material, matching MonoTerm's `window_style::apply_material`.
pub fn apply_material(window: &mut Window, glass: bool) {
    window.set_background_appearance(if glass {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Opaque
    });

    #[cfg(target_os = "macos")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
        {
            let radius = if glass { WORKSPACE_BLUR_RADIUS } else { 0 };
            unsafe {
                let _ = bd_window_set_blur_radius(appkit.ns_view.as_ptr(), radius);
            }
        }
    }
}
