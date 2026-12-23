//! Unit newtypes. Every quantity in the public API has its own type so a
//! difficulty cannot be passed where a time-to-live is expected.

macro_rules! scalar {
    ($(#[$meta:meta])* $name:ident($inner:ty)) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name($inner);

        impl $name {
            /// Wraps the raw value.
            #[must_use]
            pub const fn new(value: $inner) -> Self {
                Self(value)
            }

            /// The raw value.
            #[must_use]
            pub const fn get(self) -> $inner {
                self.0
            }
        }
    };
}

macro_rules! bytes {
    ($(#[$meta:meta])* $name:ident($len:expr)) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct $name([u8; $len]);

        impl $name {
            /// Wraps the raw bytes.
            #[must_use]
            pub const fn new(bytes: [u8; $len]) -> Self {
                Self(bytes)
            }

            /// The raw bytes.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; $len] {
                &self.0
            }
        }

        impl From<[u8; $len]> for $name {
            fn from(bytes: [u8; $len]) -> Self {
                Self(bytes)
            }
        }
    };
}

scalar! {
    /// Required number of leading zero bits of the puzzle hash.
    Difficulty(u8)
}
scalar! {
    /// The value a client searches; the 8-byte solution, big-endian.
    Nonce(u64)
}
scalar! {
    /// Selects the 32-byte MAC key.
    KeyId(u8)
}
scalar! {
    /// Unix seconds. Callers pass the current time in; the crate never reads a clock.
    UnixSecs(u64)
}
scalar! {
    /// Challenge lifetime in seconds. One byte on the wire, so at most 255.
    TtlSecs(u8)
}

bytes! {
    /// Issuer-supplied random bytes that make every challenge unique.
    Salt(8)
}
bytes! {
    /// The 16-byte binding digest that ties a challenge to its context.
    Bind(16)
}
