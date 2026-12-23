//! The reject variants of `pow-v1` section 8 and the abuse-evidence mapping.

use thiserror::Error;

/// Why a challenge and solution pair was refused. One variant per metric label.
///
/// The numeric codes are part of the contract: the native, WASM and `GDExtension`
/// bindings pass a `Reject` across their boundary as this `u8`. `0` is not a
/// reject and the codes never change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Error)]
#[repr(u8)]
pub enum Reject {
    /// Too short, or the wrong length for the layout.
    #[error("malformed challenge or solution")]
    Malformed = 1,
    /// Unknown or reserved `ver`, `alg` or `param_set`.
    #[error("unsupported version, algorithm or parameter set")]
    UnsupportedVersion = 2,
    /// `key_id` is not in the key ring.
    #[error("unknown key id")]
    UnknownKey = 3,
    /// The MAC does not match.
    #[error("bad challenge MAC")]
    BadMac = 4,
    /// Outside `issued_at` through `issued_at + ttl_s` inclusive.
    #[error("challenge expired or not yet valid")]
    Expired = 5,
    /// The binding does not match the presented context.
    #[error("binding mismatch")]
    BindMismatch = 6,
    /// The hash has fewer than `bits` leading zero bits.
    #[error("puzzle target not met")]
    BelowTarget = 7,
}

/// The door that judged the proof. Only the abuse-evidence rule for
/// [`Reject::BindMismatch`] depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Door {
    /// The game door: a solution is bound to one connection and address.
    Game,
    /// HTTPS: the binding carries no client IP, so a mismatch is an honest
    /// dual-stack or mobile client.
    Https,
}

impl Reject {
    /// Every variant in code order.
    pub const ALL: [Self; 7] = [
        Self::Malformed,
        Self::UnsupportedVersion,
        Self::UnknownKey,
        Self::BadMac,
        Self::Expired,
        Self::BindMismatch,
        Self::BelowTarget,
    ];

    /// The fixed numeric code, `1` through `7`.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The variant for a code, or `None` for `0` and anything above `7`.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Malformed),
            2 => Some(Self::UnsupportedVersion),
            3 => Some(Self::UnknownKey),
            4 => Some(Self::BadMac),
            5 => Some(Self::Expired),
            6 => Some(Self::BindMismatch),
            7 => Some(Self::BelowTarget),
            _ => None,
        }
    }

    /// The metric label, one per variant.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnsupportedVersion => "unsupported_version",
            Self::UnknownKey => "unknown_key",
            Self::BadMac => "bad_mac",
            Self::Expired => "expired",
            Self::BindMismatch => "bind_mismatch",
            Self::BelowTarget => "below_target",
        }
    }

    /// Whether this reject may count as abuse evidence (admission rule N1).
    ///
    /// Never evidence: `UnsupportedVersion`, `UnknownKey` and `Expired`; honest
    /// clients produce them after a release, a key rotation or clock skew.
    /// `BindMismatch` is evidence only at the game door. `Malformed`, `BadMac`
    /// and `BelowTarget` may be counted. A counted variant is evidence only; a
    /// block still needs every condition of the admission rules.
    #[must_use]
    pub const fn counts_as_evidence(self, door: Door) -> bool {
        match self {
            Self::Malformed | Self::BadMac | Self::BelowTarget => true,
            Self::BindMismatch => matches!(door, Door::Game),
            Self::UnsupportedVersion | Self::UnknownKey | Self::Expired => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_fixed_and_round_trip() {
        let expected = [
            (Reject::Malformed, 1),
            (Reject::UnsupportedVersion, 2),
            (Reject::UnknownKey, 3),
            (Reject::BadMac, 4),
            (Reject::Expired, 5),
            (Reject::BindMismatch, 6),
            (Reject::BelowTarget, 7),
        ];
        for (reject, code) in expected {
            assert_eq!(reject.code(), code);
            assert_eq!(Reject::from_code(code), Some(reject));
        }
        assert_eq!(Reject::from_code(0), None);
        assert_eq!(Reject::from_code(8), None);
        assert_eq!(Reject::ALL.map(Reject::code), [1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn evidence_mapping_is_the_contract_table() {
        use Door::{Game, Https};
        use Reject::*;
        let table = [
            (Malformed, true, true),
            (UnsupportedVersion, false, false),
            (UnknownKey, false, false),
            (BadMac, true, true),
            (Expired, false, false),
            (BindMismatch, true, false),
            (BelowTarget, true, true),
        ];
        for (reject, game, https) in table {
            assert_eq!(reject.counts_as_evidence(Game), game, "{reject:?} game");
            assert_eq!(reject.counts_as_evidence(Https), https, "{reject:?} https");
        }
    }

    #[test]
    fn labels_are_unique() {
        let mut labels: Vec<&str> = Reject::ALL.iter().map(|r| r.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), 7);
    }
}
