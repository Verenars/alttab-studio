//! Decode panel key presses without touching AppKit state. Physical codes are
//! from HIToolbox/Events.h. Printable text comes from charactersIgnoringModifiers
//! so holding Option throughout a switching session does not change the search.

use objc2_app_kit::NSEventModifierFlags as Flags;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    Cancel,
    Select,
    Next(isize),
    /// An auto-repeated step. It stops at the ends instead of wrapping.
    Glide(isize),
    Row(isize),
    Page(isize),
    First,
    Last,
    Erase,
    Clear,
    Search,
    Text(String),
    /// One-based slot on the visible page.
    Digit(usize),
    Close,
    Minimize,
    FullScreen,
    Zoom,
    Hide,
    Quit,
    ForceQuit,
    Help,
    Ignore,
}

/// Resolve single-letter actions only in a held Option session, before search.
/// Use layout text rather than scan codes so a dead key or a non-Latin letter
/// can never become a window-management action.
pub(crate) fn active_shortcut(
    key: Key,
    flags: Flags,
    holding: bool,
    searching: bool,
    repeated: bool,
) -> Key {
    if !holding
        || searching
        || !flags.contains(Flags::Option)
        || flags.intersects(Flags::Command | Flags::Control | Flags::Shift | Flags::Function)
    {
        return key;
    }
    let Key::Text(text) = &key else {
        return key;
    };
    let [letter] = text.as_bytes() else {
        return key;
    };
    let action = match letter.to_ascii_lowercase() {
        b'w' => Key::Close,
        b'm' => Key::Minimize,
        b'f' => Key::FullScreen,
        b'q' => Key::Quit,
        b'h' => Key::Hide,
        b's' => Key::Search,
        _ => return key,
    };
    if repeated { Key::Ignore } else { action }
}

/// Decode a KeyDown event. Option, Caps Lock and device-specific bits do not
/// change the shortcuts. Only editing and navigation may auto-repeat.
pub(crate) fn interpret(
    code: u16,
    flags: Flags,
    text: &str,
    query_empty: bool,
    compact: bool,
    repeat: bool,
) -> Key {
    let key = if code == 0x35 {
        Key::Cancel
    } else if flags.contains(Flags::Command) {
        command(code, flags, text)
    } else if flags.contains(Flags::Control) {
        Key::Ignore
    } else {
        match code {
            0x24 | 0x4c => Key::Select, // Return or keypad Enter
            0x30 => Key::Next(if flags.contains(Flags::Shift) { -1 } else { 1 }),
            0x31 if query_empty => Key::Select,
            0x31 => Key::Text(" ".into()),
            0x33 => Key::Erase,
            0x73 => Key::First,
            0x74 => Key::Page(-1),
            0x77 => Key::Last,
            0x79 => Key::Page(1),
            0x7a => Key::Help,
            0x7b => Key::Next(-1),
            0x7c => Key::Next(1),
            0x7d => Key::Row(1),
            0x7e => Key::Row(-1),
            _ => printable(code, text, query_empty && !compact),
        }
    };
    if !repeat {
        return key;
    }
    match key {
        Key::Next(direction) => Key::Glide(direction),
        Key::Row(_) | Key::Page(_) | Key::First | Key::Last | Key::Erase | Key::Text(_) => key,
        _ => Key::Ignore,
    }
}

fn command(code: u16, flags: Flags, text: &str) -> Key {
    let control = flags.contains(Flags::Control);
    let shift = flags.contains(Flags::Shift);
    if code == 0x33 && !control && !shift {
        return Key::Clear;
    }
    // A layout may swap two command letters (e.g. AZERTY). Require a real
    // command letter for close and quit, even on a physical US W or Q key.
    let letter = match text.as_bytes() {
        [byte] if byte.is_ascii_graphic() => byte.to_ascii_lowercase(),
        [] => match code {
            0x03 => b'f',
            0x04 => b'h',
            0x06 => b'z',
            0x2c => b'/',
            0x2e => b'm',
            _ => return Key::Ignore,
        },
        _ => return Key::Ignore,
    };
    match (control, shift, letter) {
        (false, _, b'/' | b'?') => Key::Help, // Shift+7 produces "/" on Turkish Q.
        (false, false, b'w') => Key::Close,
        (false, false, b'm') => Key::Minimize,
        (false, false, b'h') => Key::Hide,
        (false, false, b'q') => Key::Quit,
        (false, false, b'z') => Key::Zoom,
        (true, false, b'f') => Key::FullScreen,
        (false, false, b'f') => Key::Search,
        _ => Key::Ignore,
    }
}

fn printable(code: u16, text: &str, numbered: bool) -> Key {
    if numbered {
        match text.as_bytes() {
            [n @ b'1'..=b'9'] => return Key::Digit(usize::from(n - b'0')),
            [] => {
                // Top row and keypad in numerical order, not scan-code order.
                let row = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];
                let pad = [0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5b, 0x5c];
                if let Some(i) = row
                    .iter()
                    .zip(pad)
                    .position(|(&r, p)| code == r || code == p)
                {
                    return Key::Digit(i + 1);
                }
            }
            _ => {}
        }
    }
    // AppKit uses the private-use range for non-printing function keys.
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&c))
    {
        return Key::Ignore;
    }
    Key::Text(text.to_owned())
}

#[cfg(test)]
mod tests;
