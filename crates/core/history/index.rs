//! Per-snapshot hints for matching visible WindowServer records. A miss always
//! falls back to the complete matching rules, including minimized documents.

use super::{Entry, Stamp};

/// One slot per low byte of a window ID, 512 bytes on the stack. Zero is a
/// valid hint for an empty slot because both identity checks must still pass.
pub(super) struct WindowIndex([u16; 256]);

impl Default for WindowIndex {
    fn default() -> Self {
        Self([0; 256])
    }
}

impl WindowIndex {
    #[inline]
    pub(super) fn populate(&mut self, entries: &[Entry]) {
        debug_assert!(entries.len() <= usize::from(u16::MAX));
        // Reverse order keeps the first exact match for duplicate identities.
        for (i, entry) in entries.iter().enumerate().rev() {
            self.0[Self::slot(entry.window.id)] = i as u16;
        }
    }

    #[inline]
    fn slot(id: u32) -> usize {
        (id & 0xff) as usize
    }

    #[inline]
    pub(super) fn lookup(&self, entries: &[Entry], stamp: &Stamp, enabled: bool) -> Option<usize> {
        // The caller keeps this nonempty slice unchanged until all ranks
        // are assigned. Every slot is zero or a position within that slice.
        let i = usize::from(self.0[Self::slot(stamp.id)]);
        let window = &entries[i].window;
        (enabled && stamp.id != 0 && window.id == stamp.id && window.pid == stamp.pid).then_some(i)
    }
}
