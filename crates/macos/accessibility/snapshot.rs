//! Synchronous AX window enumeration and decoding of its native attributes.

use std::ptr::{NonNull, null};
use std::time::{Duration, Instant};

use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFNull, CFRetained, CFString, CFType, CGPoint, CGSize,
};

use super::{AxWindow, Element, QUERY_TIMEOUT, check, prepare, valid_frame};

const LATE: &str = "Pencereler zamanında okunamadı.";

/// The windows an application names, before anything is known about them.
pub(super) struct Listing {
    /// On the desktop that is showing or in the Dock, front first.
    windows: Vec<Element>,
    /// The main window, if it is on another desktop.
    pub(super) elsewhere: Option<Element>,
}

/// A stale pid results in an AX error on the first request.
pub(super) fn application(pid: i32) -> Result<Element, String> {
    if pid <= 0 {
        return Err("Geçersiz uygulama kimliği.".into());
    }
    // SAFETY: A positive pid identifies the requested application.
    let app = unsafe { AXUIElement::new_application(pid) };
    prepare(&app, pid)?;
    Ok(app)
}

pub(super) fn list(pid: i32) -> Result<Listing, String> {
    let app = application(pid)?;
    list_of(&app)
}

fn list_of(app: &AXUIElement) -> Result<Listing, String> {
    let values = attributes(app, &["AXWindows", "AXMainWindow"])?;
    decode_list(&values)
}

/// Read windows without their handles. Give up on an application that has not
/// answered every request by `deadline`.
pub(super) fn glance(pid: i32, deadline: Instant) -> Result<Vec<AxWindow>, String> {
    let app = application(pid)?;
    hurry(&app, deadline)?;
    let mut windows = Vec::new();
    for element in list_of(&app)?.windows {
        prepare(&element, pid)?;
        hurry(&element, deadline)?;
        // One without a place could be the very window in question.
        windows.extend(describe_prepared(&element)?.window(true)?);
    }
    Ok(windows)
}

/// Let the next answer of this element take no longer than until `deadline`.
fn hurry(element: &AXUIElement, deadline: Instant) -> Result<(), String> {
    let left = time_left(deadline, Instant::now()).ok_or(LATE)?;
    // SAFETY: The live element was validated by prepare. The positive timeout
    // applies to this handle only.
    check(unsafe { element.set_messaging_timeout(left.as_secs_f32()) })
}

/// The timeout for a request that has to end by `deadline`. macOS waits 1.5
/// seconds if it is below one millisecond, so do not even ask then.
fn time_left(deadline: Instant, now: Instant) -> Option<Duration> {
    let left = deadline.saturating_duration_since(now);
    (left >= Duration::from_millis(2)).then(|| left.min(QUERY_TIMEOUT))
}

fn decode_list(values: &CFArray<CFType>) -> Result<Listing, String> {
    const MISSING: &str = "Uygulama pencere listesi sağlamadı.";
    let value = values.get(0).ok_or(MISSING)?;
    let Some(list) = value.downcast_ref::<CFArray>() else {
        check_missing(&value)?;
        return Err(MISSING.into());
    };
    // SAFETY: AXWindows contains Core Foundation objects. Check the concrete
    // type of each object before treating it as an AXUIElement.
    let list = unsafe { list.cast_unchecked::<CFType>() };
    let windows = list
        .iter()
        .map(|object| object.downcast::<AXUIElement>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Geçersiz pencere.")?;
    let elsewhere = values
        .get(1)
        .and_then(|main| main.downcast::<AXUIElement>().ok())
        .filter(|main| !windows.contains(main));
    Ok(Listing { windows, elsewhere })
}

/// Read windows together with their handles, including minimized windows. This
/// performs synchronous cross-process requests.
pub(super) fn read(pid: i32, strict: bool) -> Result<Vec<(AxWindow, Element)>, String> {
    list(pid)?.read(pid, strict)
}

impl Listing {
    pub(super) fn read(self, pid: i32, strict: bool) -> Result<Vec<(AxWindow, Element)>, String> {
        let started = Instant::now();
        let mut entries = Vec::with_capacity(self.windows.len());
        for element in self.windows {
            if started.elapsed() >= Duration::from_millis(120) {
                return Err(LATE.into());
            }
            if let Some(window) = describe(pid, &element)?.window(strict)? {
                entries.push((window, element));
            }
        }
        Ok(entries)
    }
}

pub(super) enum Description {
    Window(AxWindow),
    /// No usable position or size.
    Unknown,
    Desktop,
}

impl Description {
    /// The window, if it is one with a known place. A `strict` caller has to
    /// know the place of every window.
    fn window(self, strict: bool) -> Result<Option<AxWindow>, String> {
        match self {
            Self::Window(window) => Ok(Some(window)),
            Self::Unknown if strict => Err("Tüm pencere konumları doğrulanamadı.".into()),
            Self::Unknown | Self::Desktop => Ok(None),
        }
    }
}

pub(super) fn describe(pid: i32, element: &AXUIElement) -> Result<Description, String> {
    prepare(element, pid)?;
    describe_prepared(element)
}

fn describe_prepared(element: &AXUIElement) -> Result<Description, String> {
    let names = ["AXTitle", "AXPosition", "AXSize", "AXMinimized", "AXRole"];
    let values = attributes(element, &names)?;
    if is_desktop(&values) {
        return Ok(Description::Desktop);
    }
    Ok(decode(&values)?.map_or(Description::Unknown, Description::Window))
}

fn attributes(
    element: &AXUIElement,
    names: &[&'static str],
) -> Result<CFRetained<CFArray<CFType>>, String> {
    let names: Vec<_> = names
        .iter()
        .map(|name| CFString::from_static_str(name))
        .collect();
    let names = CFArray::from_retained_objects(&names);
    let mut raw = null();
    // SAFETY: The request array contains CFStrings, and the output points to
    // storage for one +1 CFArray. Its members are CF objects, including
    // CFNull or AXValue errors for unsupported attributes.
    unsafe {
        check(element.copy_multiple_attribute_values(
            names.as_opaque(),
            AXCopyMultipleAttributeOptions::empty(),
            NonNull::from(&mut raw),
        ))?;
        let ptr = NonNull::new(raw.cast_mut()).ok_or("Pencere bilgileri eksik.")?;
        Ok(CFRetained::from_raw(ptr.cast()))
    }
}

/// Finder lists the desktop among its windows, as a scroll area that spans all
/// displays. Counting it would make Finder look open without a window.
fn is_desktop(values: &CFArray<CFType>) -> bool {
    values
        .get(4)
        .and_then(|role| role.downcast::<CFString>().ok())
        .is_some_and(|role| role.to_string() == "AXScrollArea")
}

fn decode(values: &CFArray<CFType>) -> Result<Option<AxWindow>, String> {
    let field = |i| values.get(i).ok_or("Pencere bilgileri eksik.");
    let position = field(1)?;
    let size = field(2)?;
    let (Some(position), Some(size)) = (
        position.downcast_ref::<AXValue>(),
        size.downcast_ref::<AXValue>(),
    ) else {
        return Ok(None);
    };
    let mut p = CGPoint::ZERO;
    let mut s = CGSize::ZERO;
    // SAFETY: Each output has the requested geometry type, size and alignment.
    // AXValueGetValue returns false for a different payload (e.g. AXError).
    let (position_read, size_read) = unsafe {
        (
            position.value(AXValueType::CGPoint, NonNull::from(&mut p).cast()),
            size.value(AXValueType::CGSize, NonNull::from(&mut s).cast()),
        )
    };
    if !position_read {
        check_missing(position)?;
    }
    if !size_read {
        check_missing(size)?;
    }
    if !position_read || !size_read {
        return Ok(None);
    }
    let bounds = [p.x, p.y, s.width, s.height];
    if !valid_frame(bounds) {
        return Ok(None);
    }
    let title = field(0)?;
    let title = if let Some(text) = title.downcast_ref::<CFString>() {
        text.to_string()
    } else {
        check_missing(&title)?;
        String::new()
    };
    let state = field(3)?;
    let minimized = if let Some(value) = state.downcast_ref::<CFBoolean>() {
        value.as_bool()
    } else {
        check_missing(&state)?;
        false
    };
    Ok(Some(AxWindow {
        title,
        bounds,
        minimized,
    }))
}

/// A successful bulk AX read can contain per-field errors. Never interpret
/// denied or timed-out state as "visible" and act on the wrong window.
fn check_missing(value: &CFType) -> Result<(), String> {
    if value.downcast_ref::<CFNull>().is_some() {
        return Ok(());
    }
    let Some(value) = value.downcast_ref::<AXValue>() else {
        return Err("Pencere özelliği geçersiz.".into());
    };
    let mut code = AXError::Success;
    // SAFETY: The output is a writable AXError. Other payload types return false.
    if unsafe { value.value(AXValueType::AXError, NonNull::from(&mut code).cast()) } {
        match code {
            AXError::AttributeUnsupported | AXError::NoValue => Ok(()),
            _ => check(code),
        }
    } else {
        Err("Pencere özelliği geçersiz.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: [f64; 4] = [-1536.0, -100.0, 800.0, 600.0];

    #[test]
    fn requests_share_the_time_until_the_deadline() {
        let now = Instant::now();
        let after = |ms| time_left(now + Duration::from_millis(ms), now);
        assert_eq!(after(25), Some(Duration::from_millis(25)));
        assert_eq!(after(200), Some(QUERY_TIMEOUT));
        // Less than a millisecond would block the shortcut for 1.5 seconds.
        assert_eq!(after(1), None);
        assert_eq!(time_left(now, now + QUERY_TIMEOUT), None);
    }

    #[test]
    fn a_window_without_a_place_is_missing_only_for_a_lenient_caller() {
        assert!(matches!(Description::Unknown.window(false), Ok(None)));
        assert!(Description::Unknown.window(true).is_err());
        assert!(matches!(Description::Desktop.window(true), Ok(None)));
    }

    #[test]
    fn only_the_finder_desktop_is_not_a_window() {
        let text = CFString::from_static_str;
        let title = text("Belgeler");
        let role = |name| {
            let role = text(name);
            CFArray::<CFType>::from_objects(&[&title, &title, &title, &title, &role])
        };
        assert!(is_desktop(&role("AXScrollArea")));
        for name in ["AXWindow", "AXSheet", ""] {
            assert!(!is_desktop(&role(name)));
        }
        // An app that reports no role keeps its windows.
        let flag = CFBoolean::new(true);
        let unknown = CFArray::<CFType>::from_objects(&[&title, &title, &title, &title, flag]);
        assert!(!is_desktop(&unknown));
        assert!(!is_desktop(&CFArray::empty()));
    }

    #[test]
    fn a_main_window_outside_the_list_is_on_another_desktop() -> Result<(), String> {
        // Application elements stand in for windows. No request is sent.
        // SAFETY: Creating an element only stores the positive pid.
        let element = |pid| unsafe { AXUIElement::new_application(pid) };
        let main = |list: &CFArray<CFType>, main: &CFType| -> Result<(usize, bool), String> {
            let listing = decode_list(&CFArray::from_objects(&[list.as_ref(), main]))?;
            Ok((listing.windows.len(), listing.elsewhere.is_some()))
        };
        let (first, second, copy) = (element(41), element(42), element(42));
        let list = CFArray::<CFType>::from_objects(&[&first, &second]);
        assert_eq!(main(&list, &copy)?, (2, false));
        assert_eq!(main(&list, &element(43))?, (2, true));
        assert_eq!(main(&CFArray::empty(), &first)?, (0, true));
        // Without a main window macOS returns an error value or null.
        assert_eq!(main(&list, CFBoolean::new(false))?, (2, false));

        let text = CFString::from_static_str("Belge");
        let texts = CFArray::<CFType>::from_objects(&[&text]);
        assert!(main(&texts, &first).is_err());
        assert!(decode_list(&texts).is_err());
        assert!(decode_list(&CFArray::empty()).is_err());
        Ok(())
    }

    #[test]
    fn native_values_decode_geometry_and_unicode() -> Result<(), String> {
        let mut p = CGPoint::new(LEFT[0], LEFT[1]);
        let mut s = CGSize::new(LEFT[2], LEFT[3]);
        // SAFETY: The stack values have exactly the requested C layouts and
        // AXValueCreate copies the data before returning.
        let (position, size) = unsafe {
            (
                AXValue::new(AXValueType::CGPoint, NonNull::from(&mut p).cast())
                    .ok_or("position")?,
                AXValue::new(AXValueType::CGSize, NonNull::from(&mut s).cast()).ok_or("size")?,
            )
        };
        let title = CFString::from_str("İstanbul – 🦀");
        let flag = CFBoolean::new(true);
        let values = CFArray::<CFType>::from_objects(&[&title, &position, &size, flag]);
        let parsed = decode(&values)?.ok_or("AX decoding failed")?;
        assert_eq!(parsed.title, "İstanbul – 🦀");
        assert_eq!(parsed.bounds, LEFT);
        assert!(parsed.minimized);
        let invalid = CFArray::<CFType>::from_objects(&[&title, &size, &position, flag]);
        assert!(decode(&invalid).is_err());
        assert!(decode(&CFArray::empty()).is_err());

        for mut status in [
            AXError::AttributeUnsupported,
            AXError::NoValue,
            AXError::APIDisabled,
            AXError::CannotComplete,
        ] {
            // SAFETY: AXValueCreate copies the matching stack AXError before returning.
            let error =
                unsafe { AXValue::new(AXValueType::AXError, NonNull::from(&mut status).cast()) }
                    .ok_or("error")?;
            let values = CFArray::<CFType>::from_objects(&[&title, &position, &size, &error]);
            if matches!(status, AXError::AttributeUnsupported | AXError::NoValue) {
                assert!(!decode(&values)?.ok_or("non-minimizable window")?.minimized);
            } else {
                let message = check(status).err();
                assert_eq!(decode(&values).err(), message);
                let denied_title =
                    CFArray::<CFType>::from_objects(&[&error, &position, &size, flag]);
                assert_eq!(decode(&denied_title).err(), message);
                let denied_size =
                    CFArray::<CFType>::from_objects(&[&title, &position, &error, flag]);
                assert_eq!(decode(&denied_size).err(), message);
            }
        }
        Ok(())
    }
}
