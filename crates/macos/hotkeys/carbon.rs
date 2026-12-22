//! Public HIToolbox ABI and ownership of its thread-bound registrations.

use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

use objc2::MainThreadMarker;

use super::{Event, EventHotKeyId, HANDLER, OPTION, SHIFT, SIGNATURE, TAB, same_app_key};

const NOT_HANDLED: i32 = -9874;
const PRESSED: u32 = 5; // kEventHotKeyPressed
const RELEASED: u32 = 6; // kEventHotKeyReleased

pub(super) struct Target {
    raw: NonNull<c_void>,
    main: MainThreadMarker,
}
pub(super) struct Listener(NonNull<c_void>);
pub(super) struct Key(NonNull<c_void>);

impl Target {
    pub(super) fn application(main: MainThreadMarker) -> Result<Self, String> {
        // SAFETY: main thread verified by the marker. The application owns
        // this target for its entire lifetime.
        NonNull::new(unsafe { GetApplicationEventTarget() })
            .map(|raw| Self { raw, main })
            .ok_or_else(|| "macOS olay hedefi alınamadı.".into())
    }

    pub(super) fn listen(&self) -> Result<Listener, String> {
        let specs = [PRESSED, RELEASED].map(|kind| EventTypeSpec {
            class: u32::from_be_bytes(*b"keyb"),
            kind,
        });
        let mut listener = null_mut();
        // SAFETY: Carbon copies the event specs. Both the callback and the
        // application target outlive the registration. No user data is borrowed.
        let status = unsafe {
            InstallEventHandler(
                self.raw.as_ptr(),
                shortcut,
                specs.len(),
                specs.as_ptr(),
                null_mut(),
                &mut listener,
            )
        };

        NonNull::new(listener)
            .filter(|_| status == 0)
            .map(Listener)
            .ok_or_else(|| format!("Kısayol dinleyicisi kurulamadı (OSStatus {status})."))
    }

    pub(super) fn pair(&self, code: u32) -> Result<[Key; 2], String> {
        let bind = |modifiers| {
            let mut key = null_mut();
            let id = EventHotKeyId {
                signature: SIGNATURE,
                id: code | modifiers,
            };
            // SAFETY: the application target is live on this thread, and key
            // is writable. Exclusive registration reports shortcut conflicts.
            let status =
                unsafe { RegisterEventHotKey(code, modifiers, id, self.raw.as_ptr(), 1, &mut key) };
            NonNull::new(key)
                .filter(|_| status == 0)
                .map(Key)
                .ok_or_else(|| {
                    let shift = if modifiers & SHIFT != 0 { "⇧" } else { "" };
                    let name = if code == TAB {
                        "Tab".into()
                    } else {
                        same_app_key(self.main)
                    };
                    format!("⌥{shift}{name} kaydedilemedi (OSStatus {status}).")
                })
        };
        // A failed reverse registration also drops the first temporary.
        Ok([bind(OPTION)?, bind(OPTION | SHIFT)?])
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: this guard owns the installed listener on the main thread.
        unsafe { RemoveEventHandler(self.0.as_ptr()) };
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: each successful registration has exactly one main-thread owner.
        unsafe { UnregisterEventHotKey(self.0.as_ptr()) };
    }
}

type Ref = *mut c_void;

// SAFETY: Installed only with InstallEventHandler on the application target.
// Carbon supplies a live EventRef for the duration of this callback.
unsafe extern "C" fn shortcut(_: Ref, event: Ref, _: Ref) -> i32 {
    let mut key = EventHotKeyId {
        signature: 0,
        id: 0,
    };
    let mut size = 0;
    // SAFETY: Carbon provides a live event for this callback. The requested
    // type is EventHotKeyID and the destination exactly matches its C layout.
    let status = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"), // kEventParamDirectObject
            u32::from_be_bytes(*b"hkid"), // typeEventHotKeyID
            null_mut(),
            size_of::<EventHotKeyId>(),
            &mut size,
            (&raw mut key).cast(),
        )
    };
    if status != 0 || size != size_of::<EventHotKeyId>() {
        return NOT_HANDLED;
    }
    let (Some(step), Some(handler)) = (key.direction(), HANDLER.get()) else {
        return NOT_HANDLED;
    };
    // SAFETY: The same live event, which Carbon does not modify here.
    let action = match unsafe { GetEventKind(event) } {
        PRESSED => Event::Pressed(step),
        RELEASED => Event::Released,
        _ => return NOT_HANDLED,
    };
    let _ = std::panic::catch_unwind(|| handler(action));
    0
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

// SAFETY: Signatures follow CarbonEvents.h and CarbonEventsCore.h.
// ItemCount and ByteCount are unsigned
// long on macOS, while OSStatus is SInt32 even on 64-bit Apple Silicon.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        callback: unsafe extern "C" fn(Ref, Ref, Ref) -> i32,
        count: usize,
        events: *const EventTypeSpec,
        context: Ref,
        out: *mut Ref,
    ) -> i32;
    fn RemoveEventHandler(listener: Ref) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: Ref,
        options: u32,
        out: *mut Ref,
    ) -> i32;
    fn UnregisterEventHotKey(key: Ref) -> i32;
    fn GetEventKind(event: Ref) -> u32;
    fn GetEventParameter(
        event: Ref,
        name: u32,
        ty: u32,
        actual: *mut u32,
        capacity: usize,
        size: *mut usize,
        data: Ref,
    ) -> i32;
}
