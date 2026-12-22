//! Parse WindowServer dictionaries into the portable catalog in front-to-back order.

use super::pending::Pending;
use alttab_core::Window;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer,
    kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};

type Description = CFDictionary<CFString, CFType>;

/// Requests in flight while looking up single windows. More do not help.
const WORKERS: usize = 4;

/// Keep WindowServer's z-order, including multiple windows of one process.
pub fn list(own_pid: i32) -> Result<Vec<Window>, String> {
    list_for(own_pid, None)
}

/// Skip unrelated owners before parsing names, titles and geometry during
/// same-application switching. The OS still supplies one consistent snapshot.
pub fn list_for(own_pid: i32, only: Option<i32>) -> Result<Vec<Window>, String> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    Ok(describe_all(options)?
        .iter()
        .filter_map(|entry| read_window(&entry, own_pid, only))
        .collect())
}

/// Where a window is at the moment.
#[derive(Clone, Debug)]
pub enum Place {
    /// On a desktop that is showing.
    Here,
    /// Open on another desktop, possibly in full screen.
    Elsewhere(Window),
    /// Closed, minimized, hidden or behind another tab.
    Nowhere,
}

/// Look up windows by identifier and answer in the same order.
///
/// The complete list keeps windows that are closed, minimized, hidden or behind
/// another tab, and so does a request for several identifiers. Asked for a
/// single one, however, WindowServer answers only while the window is open on
/// some desktop.
///
/// # Errors
///
/// Fails if WindowServer does not answer in time.
pub fn locate(ids: &[u32]) -> Result<Vec<Place>, String> {
    let queries: Vec<_> = shares(ids)
        .map(|ids| {
            let ids = ids.to_vec();
            Pending::request(move || {
                ids.into_iter()
                    .map(locate_one)
                    .collect::<Result<Vec<_>, _>>()
            })
        })
        .collect();
    let mut places = Vec::with_capacity(ids.len());
    for query in queries {
        places.extend(query.collect()?);
    }
    Ok(places)
}

/// One share for each request. Joined together they are in the original order.
fn shares(ids: &[u32]) -> impl Iterator<Item = &[u32]> {
    ids.chunks(ids.len().div_ceil(WORKERS).max(1))
}

/// A window that has closed yields an empty list, a failed request none.
fn locate_one(id: u32) -> Result<Place, String> {
    if id == kCGNullWindowID {
        return Ok(Place::Nowhere);
    }
    let entries = describe(CGWindowListOption::OptionIncludingWindow, id)?;
    Ok(entries.get(0).map_or(Place::Nowhere, |entry| {
        place(&entry, std::process::id().cast_signed())
    }))
}

fn place(entry: &Description, own_pid: i32) -> Place {
    // SAFETY: An immutable CFString constant exported by CoreGraphics.
    let key = unsafe { kCGWindowIsOnscreen };
    let showing = entry
        .get(key)
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .is_some_and(|value| value.as_bool());
    if showing {
        return Place::Here;
    }
    read_window(entry, own_pid, None).map_or(Place::Nowhere, Place::Elsewhere)
}

/// All windows of one application on desktops that are not showing.
///
/// # Errors
///
/// Fails if WindowServer does not answer in time.
pub fn elsewhere(pid: i32) -> Result<Vec<Window>, String> {
    let options = CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements;
    let own_pid = std::process::id().cast_signed();
    let known: Vec<_> = describe_all(options)?
        .iter()
        .filter_map(|entry| read_window(&entry, own_pid, Some(pid)))
        .map(|window| window.id)
        .collect();
    Ok(locate(&known)?
        .into_iter()
        .filter_map(|place| match place {
            Place::Elsewhere(window) => Some(window),
            Place::Here | Place::Nowhere => None,
        })
        .collect())
}

fn describe_all(options: CGWindowListOption) -> Result<CFRetained<CFArray<Description>>, String> {
    describe(options, kCGNullWindowID)
}

fn describe(
    options: CGWindowListOption,
    relative_to: u32,
) -> Result<CFRetained<CFArray<Description>>, String> {
    let entries = CGWindowListCopyWindowInfo(options, relative_to)
        .ok_or("WindowServer pencere listesini döndürmedi.")?;
    // SAFETY: CGWindow.h specifies an array of dictionaries with CFString
    // keys and CF objects as values. Check each value's dynamic type below.
    Ok(unsafe { CFRetained::cast_unchecked::<CFArray<Description>>(entries) })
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
    fn a_record_that_is_not_on_screen_belongs_to_another_desktop() {
        let away = fixture(0, 1.0, 400.0, true);
        assert!(matches!(place(&away, 99), Place::Elsewhere(w) if w.id == 42));
        assert!(matches!(place(&away, 88), Place::Nowhere));
        let overlay = fixture(3, 1.0, 400.0, true);
        assert!(matches!(place(&overlay, 99), Place::Nowhere));

        // SAFETY: An immutable CFString constant exported by CoreGraphics.
        let key = unsafe { kCGWindowIsOnscreen };
        for showing in [true, false] {
            let value: &CFType = CFBoolean::new(showing);
            let entry = Description::from_slices(&[key], &[value]);
            assert_eq!(matches!(place(&entry, 99), Place::Here), showing);
        }
    }

    #[test]
    fn few_requests_cover_every_identifier_in_order() {
        for count in 0..=3 * WORKERS {
            let ids: Vec<_> = (1_u32..).take(count).collect();
            let shares: Vec<_> = shares(&ids).collect();
            assert!(shares.len() <= WORKERS);
            assert!(shares.iter().all(|share| !share.is_empty()));
            assert_eq!(shares.concat(), ids);
        }
        assert!(matches!(locate_one(kCGNullWindowID), Ok(Place::Nowhere)));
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
