//! Parse WindowServer dictionaries into the portable catalog in front-to-back order.

use alttab_core::Window;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowName,
    kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};

type Description = CFDictionary<CFString, CFType>;

/// Keep WindowServer's z-order, including multiple windows of one process.
pub fn list(own_pid: i32) -> Result<Vec<Window>, String> {
    list_for(own_pid, None)
}

/// Skip unrelated owners before parsing names, titles and geometry during
/// same-application switching. The OS still supplies one consistent snapshot.
pub fn list_for(own_pid: i32, only: Option<i32>) -> Result<Vec<Window>, String> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let snapshot = CGWindowListCopyWindowInfo(options, kCGNullWindowID)
        .ok_or_else(|| "WindowServer pencere listesini döndürmedi.".to_owned())?;
    // SAFETY: CGWindow.h specifies an array of dictionaries with CFString
    // keys and CF objects as values. Check each value's dynamic type below.
    let entries = unsafe { snapshot.cast_unchecked::<Description>() };
    Ok(entries
        .iter()
        .filter_map(|entry| read_window(&entry, own_pid, only))
        .collect())
}

fn number(entry: &Description, key: &CFString) -> Option<CFRetained<CFNumber>> {
    entry.get(key)?.downcast().ok()
}

fn text(entry: &Description, key: &CFString) -> String {
    entry
        .get(key)
        .and_then(|value| value.downcast::<CFString>().ok())
        .map_or_else(String::new, |value| value.to_string())
}

fn keys() -> [&'static CFString; 7] {
    // SAFETY: These are immutable CFString constants exported by CoreGraphics
    // for the lifetime of the process on all supported versions of macOS.
    unsafe {
        [
            kCGWindowLayer,
            kCGWindowOwnerPID,
            kCGWindowAlpha,
            kCGWindowBounds,
            kCGWindowOwnerName,
            kCGWindowNumber,
            kCGWindowName,
        ]
    }
}

fn read_window(entry: &Description, own_pid: i32, only: Option<i32>) -> Option<Window> {
    let [layer, owner, opacity, frame, name, number_key, title_key] = keys();
    // Normal windows occupy level zero. Skip menus, overlays and our panel
    // before allocating strings or decoding geometry.
    if number(entry, layer)?.as_i32()? != 0 {
        return None;
    }
    let pid = number(entry, owner)?.as_i32()?;
    if pid <= 0
        || pid == own_pid
        || only.is_some_and(|target| target != pid)
        || number(entry, opacity)?.as_f64()? <= 0.0
    {
        return None;
    }

    let dict = entry.get(frame)?.downcast::<CFDictionary>().ok()?;
    let mut rect = CGRect::ZERO;
    // SAFETY: kCGWindowBounds contains a CGRect dictionary per CGWindow.h.
    // The retained dictionary and the writable rect live through the call.
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&dict), &mut rect) } {
        return None;
    }
    let bounds = [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ];
    // Exclude tiny helper surfaces without discarding compact dialogs or
    // windows on displays above or to the left of the main display.
    if !bounds.iter().all(|n| n.is_finite()) || bounds[2] < 48.0 || bounds[3] < 32.0 {
        return None;
    }

    let app = text(entry, name);
    if app.is_empty() || matches!(app.as_str(), "Dock" | "Window Server" | "WindowManager") {
        return None;
    }
    let id = number(entry, number_key)?.as_i32()?.cast_unsigned();
    if id == kCGNullWindowID {
        return None;
    }
    let title = text(entry, title_key);
    Some(Window {
        id,
        pid,
        app,
        title,
        bounds,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CGPoint, CGSize};
    use objc2_core_graphics::CGRectCreateDictionaryRepresentation;

    fn fixture(level: i32, alpha: f64, width: f64, titled: bool) -> CFRetained<Description> {
        let layer = CFNumber::new_i32(level);
        let owner = CFNumber::new_i32(88);
        let opacity = CFNumber::new_f64(alpha);
        let frame = CGRectCreateDictionaryRepresentation(CGRect::new(
            CGPoint::new(-480.0, -50.0),
            CGSize::new(width, 200.0),
        ));
        let name = CFString::from_str("Örnek");
        let id = CFNumber::new_i32(42);
        let title = CFString::from_str("Pencere");
        let values: [&CFType; 7] = [&layer, &owner, &opacity, &frame, &name, &id, &title];
        let count = if titled { 7 } else { 6 };
        Description::from_slices(&keys()[..count], &values[..count])
    }

    #[test]
    fn redacted_title_preserves_identity_and_negative_display_coordinates()
    -> Result<(), &'static str> {
        let window =
            read_window(&fixture(0, 1.0, 400.0, false), 99, None).ok_or("missing window")?;
        assert_eq!((window.id, window.pid), (42, 88));
        assert_eq!(window.app, "Örnek");
        assert!(window.title.is_empty());
        assert_eq!(window.bounds, [-480.0, -50.0, 400.0, 200.0]);
        Ok(())
    }

    #[test]
    fn filters_own_panel_overlays_and_hidden_surfaces() {
        let visible = fixture(0, 1.0, 400.0, true);
        assert!(read_window(&visible, 99, None).is_some_and(|w| w.title == "Pencere"));
        assert!(read_window(&visible, 88, None).is_none());
        assert!(read_window(&visible, 99, Some(87)).is_none());
        assert!(read_window(&visible, 99, Some(88)).is_some());
        assert!(read_window(&fixture(3, 1.0, 400.0, true), 99, None).is_none());
        assert!(read_window(&fixture(0, 0.0, 400.0, true), 99, None).is_none());
        assert!(read_window(&fixture(0, 1.0, 1.0, true), 99, None).is_none());
        assert!(read_window(&Description::empty(), 99, None).is_none());
    }
}
