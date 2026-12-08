//! Detects when the user is actively dragging a file over MailCraft, Thunderbird,
//! or Microsoft Outlook on macOS so CraftDrop can show a floating Drop Shelf.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum HoverTarget {
    MailCraft,
    Thunderbird,
    Outlook,
}

impl HoverTarget {
    pub fn title(self) -> &'static str {
        match self {
            HoverTarget::MailCraft => "MailCraft Klasörüne Bırak",
            HoverTarget::Thunderbird => "Thunderbird'e Ekle",
            HoverTarget::Outlook => "Microsoft Outlook'a Ekle",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            HoverTarget::MailCraft => "Dosyayı bırakın → klasör seçici açılsın",
            HoverTarget::Thunderbird => "Dosyayı bırakın → Thunderbird'de ekli ileti açılsın",
            HoverTarget::Outlook => "Dosyayı bırakın → Outlook'ta ekli ileti açılsın",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DragHoverInfo {
    /// Target mail app currently under the cursor while dragging a file.
    pub target: Option<HoverTarget>,
    /// True when the cursor is over our own CraftDrop shelf window during a file drag.
    pub over_self: bool,
    /// True when the left mouse button is currently held down.
    pub mouse_down: bool,
    /// Cursor position in screen points (top-left origin).
    pub cursor_x: f32,
    pub cursor_y: f32,
}

/// Dispatch dropped files to Thunderbird or Microsoft Outlook on macOS.
pub fn dispatch_to_external_client(target: HoverTarget, files: &[PathBuf]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        match target {
            HoverTarget::MailCraft => Ok(()),
            HoverTarget::Thunderbird => {
                let urls: Vec<String> = files
                    .iter()
                    .map(|p| {
                        let raw = p.to_string_lossy();
                        let encoded = raw.replace('%', "%25").replace(' ', "%20").replace(',', "%2C");
                        format!("file://{}", encoded)
                    })
                    .collect();
                let compose_arg = format!("attachment='{}'", urls.join(","));
                let tb_bin = "/Applications/Thunderbird.app/Contents/MacOS/thunderbird";
                let status = if std::path::Path::new(tb_bin).is_file() {
                    Command::new(tb_bin)
                        .args(["-compose", &compose_arg])
                        .spawn()
                } else {
                    Command::new("open")
                        .args(["-a", "Thunderbird", "--args", "-compose", &compose_arg])
                        .spawn()
                };
                status
                    .map(|_| ())
                    .map_err(|e| format!("Thunderbird açılamadı: {}", e))
            }
            HoverTarget::Outlook => {
                let mut cmd = Command::new("open");
                cmd.args(["-a", "Microsoft Outlook"]);
                for f in files {
                    cmd.arg(f);
                }
                cmd.spawn()
                    .map(|_| ())
                    .map_err(|e| format!("Microsoft Outlook açılamadı: {}", e))
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (target, files);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub struct DragWatcher {
    last_idle_drag_change_count: isize,
    active_file_drag: bool,
}

#[cfg(target_os = "macos")]
impl DragWatcher {
    pub fn new() -> Self {
        let initial = macos::drag_pasteboard_change_count();
        Self {
            last_idle_drag_change_count: initial,
            active_file_drag: false,
        }
    }

    pub fn poll(&mut self) -> DragHoverInfo {
        let mouse_down = macos::is_left_mouse_down();
        let change_count = macos::drag_pasteboard_change_count();

        if !mouse_down {
            self.active_file_drag = false;
            self.last_idle_drag_change_count = change_count;
            return DragHoverInfo::default();
        }

        if !self.active_file_drag && change_count != self.last_idle_drag_change_count {
            if macos::drag_pasteboard_has_files() {
                self.active_file_drag = true;
            }
        }

        let (cx, cy) = macos::cursor_position();
        if !self.active_file_drag {
            return DragHoverInfo {
                target: None,
                over_self: false,
                mouse_down: true,
                cursor_x: cx,
                cursor_y: cy,
            };
        }

        let (target, over_self) = macos::detect_window_under_cursor(cx as f64, cy as f64);
        DragHoverInfo {
            target,
            over_self,
            mouse_down: true,
            cursor_x: cx,
            cursor_y: cy,
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub struct DragWatcher;

#[cfg(not(target_os = "macos"))]
impl DragWatcher {
    pub fn new() -> Self {
        Self
    }

    pub fn poll(&mut self) -> DragHoverInfo {
        DragHoverInfo::default()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::HoverTarget;
    use core_foundation::array::CFArray;
    use core_foundation::base::{CFRelease, CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
        fn CGRectMakeWithDictionaryRepresentation(
            dict: *const c_void,
            rect: *mut CGRect,
        ) -> bool;
    }

    pub fn is_left_mouse_down() -> bool {
        unsafe { CGEventSourceButtonState(0, 0) }
    }

    pub fn cursor_position() -> (f32, f32) {
        unsafe {
            let ev = CGEventCreate(std::ptr::null());
            if ev.is_null() {
                return (0.0, 0.0);
            }
            let pt = CGEventGetLocation(ev);
            CFRelease(ev);
            (pt.x as f32, pt.y as f32)
        }
    }

    pub fn drag_pasteboard_change_count() -> isize {
        unsafe {
            let name = NSString::from_str("Apple CFPasteboard drag");
            let pb = NSPasteboard::pasteboardWithName(&name);
            pb.changeCount()
        }
    }

    pub fn drag_pasteboard_has_files() -> bool {
        unsafe {
            let name = NSString::from_str("Apple CFPasteboard drag");
            let pb = NSPasteboard::pasteboardWithName(&name);
            let Some(types) = pb.types() else {
                return false;
            };
            let count = types.count();
            for i in 0..count {
                let t = types.objectAtIndex(i);
                let s = t.to_string();
                if s == "public.file-url" || s == "NSFilenamesPboardType" {
                    return true;
                }
            }
            false
        }
    }

    pub fn detect_window_under_cursor(x: f64, y: f64) -> (Option<HoverTarget>, bool) {
        let raw_arr = unsafe { CGWindowListCopyWindowInfo(17, 0) };
        if raw_arr.is_null() {
            return (None, false);
        }
        let arr: CFArray<CFDictionary<CFString, CFType>> =
            unsafe { CFArray::wrap_under_create_rule(raw_arr as _) };

        let key_layer = CFString::new("kCGWindowLayer");
        let key_owner = CFString::new("kCGWindowOwnerName");
        let key_bounds = CFString::new("kCGWindowBounds");

        for dict in arr.iter() {
            let layer = dict
                .find(&key_layer)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i32())
                .unwrap_or(-1);
            if layer != 0 {
                continue;
            }

            let Some(bounds_val) = dict.find(&key_bounds) else {
                continue;
            };
            let mut rect = CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(0.0, 0.0));
            let ok = unsafe {
                CGRectMakeWithDictionaryRepresentation(bounds_val.as_CFTypeRef(), &mut rect)
            };
            if !ok {
                continue;
            }

            let inside = x >= rect.origin.x
                && x <= rect.origin.x + rect.size.width
                && y >= rect.origin.y
                && y <= rect.origin.y + rect.size.height;
            if !inside {
                continue;
            }

            let owner = dict
                .find(&key_owner)
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string())
                .unwrap_or_default();
            let lower = owner.to_lowercase();

            if lower == "craftdrop" {
                return (None, true);
            }
            if lower == "mailcraft" {
                return (Some(HoverTarget::MailCraft), false);
            }
            if lower == "thunderbird" {
                return (Some(HoverTarget::Thunderbird), false);
            }
            if lower == "microsoft outlook" || lower == "outlook" {
                return (Some(HoverTarget::Outlook), false);
            }
            return (None, false);
        }

        (None, false)
    }
}
