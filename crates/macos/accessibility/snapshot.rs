//! Synchronous AX window enumeration and decoding of its native attributes.

use std::ptr::{NonNull, null};
use std::time::{Duration, Instant};

use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFNull, CFRetained, CFString, CFType, CGPoint, CGSize,
};

use super::{AxWindow, attribute, check, prepare, valid_frame};

/// Include minimized windows. This performs synchronous cross-process requests.
pub fn windows(pid: i32) -> Result<Vec<AxWindow>, String> {
    read(pid, false, |window, _| window)
}

// Metadata requests collect only plain Rust values. Window actions also keep
// the fresh AX handles so that the matched element can be addressed directly.
pub(super) fn read<T>(
    pid: i32,
    strict: bool,
    collect: impl Fn(AxWindow, CFRetained<AXUIElement>) -> T,
) -> Result<Vec<T>, String> {
    if pid <= 0 {
        return Err("Geçersiz uygulama kimliği.".into());
    }
    let started = Instant::now();
    // SAFETY: A positive pid identifies the requested application. A stale pid
    // results in an AX error on the attribute read below.
    let app = unsafe { AXUIElement::new_application(pid) };
    prepare(&app, pid)?;
    let list = attribute(&app, "AXWindows")?
        .downcast::<CFArray>()
        .map_err(|_| "Uygulama pencere listesi sağlamadı.")?;
    // SAFETY: AXWindows contains Core Foundation objects. Check the concrete
    // type of each object before treating it as an AXUIElement.
    let list = unsafe { list.cast_unchecked::<CFType>() };
    let names = CFArray::from_retained_objects(
        &["AXTitle", "AXPosition", "AXSize", "AXMinimized"].map(CFString::from_static_str),
    );
    let mut entries = Vec::with_capacity(list.len());
    for object in list {
        if started.elapsed() >= Duration::from_millis(120) {
            return Err("Pencereler zamanında okunamadı.".into());
        }
        let element = object
            .downcast::<AXUIElement>()
            .map_err(|_| "Geçersiz pencere.")?;
        prepare(&element, pid)?;
        if let Some(window) = describe(&element, &names)? {
            entries.push(collect(window, element));
        } else if strict {
            return Err("Tüm pencere konumları doğrulanamadı.".into());
        }
    }
    Ok(entries)
}

fn describe(element: &AXUIElement, names: &CFArray<CFString>) -> Result<Option<AxWindow>, String> {
    let mut raw = null();
    // SAFETY: The request array contains CFStrings, and the output points to
    // storage for one +1 CFArray. Its members are CF objects, including
    // CFNull or AXValue errors for unsupported attributes.
    let values: CFRetained<CFArray<CFType>> = unsafe {
        check(element.copy_multiple_attribute_values(
            names.as_opaque(),
            AXCopyMultipleAttributeOptions::empty(),
            NonNull::from(&mut raw),
        ))?;
        let ptr = NonNull::new(raw.cast_mut()).ok_or("Pencere bilgileri eksik.")?;
        CFRetained::from_raw(ptr.cast())
    };
    decode(&values)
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
