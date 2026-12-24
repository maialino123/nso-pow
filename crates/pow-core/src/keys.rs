//! The caller-built MAC key ring. The crate stores no key anywhere else.

use core::fmt;

use thiserror::Error;
use zeroize::Zeroize;

use crate::KeyId;

/// Most keys a ring holds. Rotation needs two live keys (current and
/// previous); a few more allow a long overlap without a heap.
pub const MAX_KEYS: usize = 8;

/// Secret material that is zeroized whenever an owner of it is dropped.
///
/// `Clone` yields a second owner with its own `Drop`, so every copy is wiped.
#[derive(Clone)]
struct Wiped<T: Zeroize>(T);

impl<T: Zeroize> Drop for Wiped<T> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// A 32-byte MAC key. Its `Debug` output is redacted and there is no getter.
///
/// The 32 bytes are zeroized when the key is dropped, and so is every clone
/// and every key a [`KeyRing`] drops or [`removes`](KeyRing::remove). This
/// covers the storage this crate owns: [`Key::new`] takes the array by value,
/// so a copy the caller keeps, residue left by moving a key or a ring, and the
/// key words BLAKE3 copies into its own state while hashing are out of reach.
#[derive(Clone)]
pub struct Key(Wiped<[u8; 32]>);

impl Key {
    /// Wraps 32 key bytes.
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(Wiped(bytes))
    }

    pub(crate) const fn as_array(&self) -> &[u8; 32] {
        &self.0.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(<redacted>)")
    }
}

/// Why a key could not be added to a [`KeyRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum KeyRingError {
    /// A key with this id is already present; a `key_id` is never rebound
    /// while challenges under the old binding can still be valid.
    #[error("key id {0:?} is already bound")]
    Duplicate(KeyId),
    /// The ring holds [`MAX_KEYS`] keys.
    #[error("key ring is full")]
    Full,
}

/// Live MAC keys by [`KeyId`], in a fixed-size array: lookups allocate nothing.
///
/// Rotation (`pow-v1` section 4): insert the new key under an unused id, issue
/// with it, keep the old key for at least 256 s after the last challenge issued
/// under it, then [`remove`](Self::remove) it.
#[derive(Clone, Debug, Default)]
pub struct KeyRing {
    slots: [Option<(KeyId, Key)>; MAX_KEYS],
}

impl KeyRing {
    /// An empty ring.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a key.
    ///
    /// # Errors
    ///
    /// [`KeyRingError::Duplicate`] when `id` is already bound,
    /// [`KeyRingError::Full`] when no slot is free.
    pub fn insert(&mut self, id: KeyId, key: Key) -> Result<(), KeyRingError> {
        if self.contains(id) {
            return Err(KeyRingError::Duplicate(id));
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(KeyRingError::Full)?;
        *slot = Some((id, key));
        Ok(())
    }

    /// Drops the key under `id`; returns whether there was one. The key is
    /// zeroized where it sits in the ring.
    pub fn remove(&mut self, id: KeyId) -> bool {
        let Some(slot) = self
            .slots
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|(k, _)| *k == id))
        else {
            return false;
        };
        // Assign, never `Option::take`: assignment drops the old key in place,
        // so the ring's own slot is wiped. `take` moves the key to a temporary,
        // wipes that, and leaves the key bytes behind in the slot.
        *slot = None;
        true
    }

    /// Whether a key is bound to `id`.
    #[must_use]
    pub fn contains(&self, id: KeyId) -> bool {
        self.get(id).is_some()
    }

    /// Number of live keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Whether the ring holds no key.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn get(&self, id: KeyId) -> Option<&Key> {
        self.slots
            .iter()
            .flatten()
            .find_map(|(k, key)| (*k == id).then_some(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(b: u8) -> Key {
        Key::new([b; 32])
    }

    #[test]
    fn insert_get_remove() {
        let mut ring = KeyRing::new();
        assert!(ring.is_empty());
        ring.insert(KeyId::new(1), key(1)).unwrap();
        ring.insert(KeyId::new(2), key(2)).unwrap();
        assert_eq!(ring.len(), 2);
        assert!(
            ring.get(KeyId::new(2))
                .is_some_and(|k| k.as_array() == &[2; 32])
        );
        assert!(ring.get(KeyId::new(3)).is_none());
        assert!(!ring.is_empty());
        assert!(ring.remove(KeyId::new(1)));
        assert!(!ring.remove(KeyId::new(1)));
        assert_eq!(ring.len(), 1);
        assert!(
            !ring.contains(KeyId::new(1)),
            "remove dropped the wrong key"
        );
        assert!(ring.contains(KeyId::new(2)), "remove dropped the wrong key");
    }

    #[test]
    fn a_key_id_is_never_rebound() {
        let mut ring = KeyRing::new();
        ring.insert(KeyId::new(1), key(1)).unwrap();
        assert_eq!(
            ring.insert(KeyId::new(1), key(9)),
            Err(KeyRingError::Duplicate(KeyId::new(1)))
        );
        assert!(
            ring.get(KeyId::new(1))
                .is_some_and(|k| k.as_array() == &[1; 32])
        );
    }

    #[test]
    fn full_ring_refuses() {
        let mut ring = KeyRing::new();
        for i in 0..8u8 {
            ring.insert(KeyId::new(i), key(i)).unwrap();
        }
        assert_eq!(
            ring.insert(KeyId::new(100), key(1)),
            Err(KeyRingError::Full)
        );
        assert!(ring.remove(KeyId::new(3)));
        ring.insert(KeyId::new(100), key(1)).unwrap();
    }

    type Flag = std::rc::Rc<core::cell::Cell<bool>>;
    type Flags = std::rc::Rc<core::cell::RefCell<Vec<Flag>>>;

    /// A secret that records, on its own flag, that it was zeroized. Every
    /// clone gets its own flag, so a wipe of the wrong value is visible.
    struct Probe {
        wiped: Flag,
        all: Flags,
    }

    impl Probe {
        fn new(all: &Flags) -> Self {
            let wiped = Flag::default();
            all.borrow_mut().push(wiped.clone());
            Self {
                wiped,
                all: all.clone(),
            }
        }
    }

    impl Clone for Probe {
        fn clone(&self) -> Self {
            Self::new(&self.all)
        }
    }

    impl Zeroize for Probe {
        fn zeroize(&mut self) {
            self.wiped.set(true);
        }
    }

    #[test]
    fn every_owner_wipes_itself_on_drop() {
        let all = Flags::default();
        let original = Wiped(Probe::new(&all));
        let copy = original.clone();
        let flags = all.borrow().clone();
        assert_eq!(flags.len(), 2, "a clone is a second owner");
        assert!(
            flags.iter().all(|f| !f.get()),
            "nothing is wiped while owned"
        );
        drop(copy);
        assert!(flags[1].get(), "the clone was not wiped");
        assert!(
            !flags[0].get(),
            "dropping the clone wiped the original early"
        );
        drop(original);
        assert!(flags[0].get(), "the original was not wiped");
        assert_eq!(all.borrow().len(), 2, "drop made a stray copy");
    }

    #[test]
    fn keys_and_rings_own_drop_glue() {
        assert!(core::mem::needs_drop::<Key>(), "Key lost its wipe");
        assert!(
            core::mem::needs_drop::<KeyRing>(),
            "KeyRing does not drop its keys"
        );
    }

    #[test]
    fn debug_never_shows_key_bytes() {
        let mut ring = KeyRing::new();
        ring.insert(KeyId::new(1), key(0xAB)).unwrap();
        let shown = format!("{ring:?} {:?}", key(0xAB));
        assert!(!shown.contains("171") && !shown.to_lowercase().contains("ab, ab"));
        assert!(shown.contains("redacted"));
    }
}
