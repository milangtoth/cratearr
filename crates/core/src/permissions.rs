// Ported from Seerr (https://github.com/seerr-team/seerr), server/lib/permissions.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
//
// Numeric values are identical to Seerr's so the copied frontend keeps working.
// Movie/TV-specific bits carry music meanings (docs/04-data-model.md §3).
// Never use bit 31: the frontend checks permissions with JS `&` (signed 32-bit).

/// Permission bitmask values (Seerr-compatible).
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Permission {
    None = 0,
    Admin = 2,
    ManageSettings = 4,
    ManageUsers = 8,
    ManageRequests = 16,
    Request = 32,
    Vote = 64,
    AutoApprove = 128,
    /// Seerr `AUTO_APPROVE_MOVIE`.
    AutoApproveAlbum = 256,
    /// Seerr `AUTO_APPROVE_TV`.
    AutoApproveArtist = 512,
    /// Seerr `REQUEST_4K`: secondary Lidarr instance.
    RequestSecondary = 1024,
    RequestSecondaryAlbum = 2048,
    RequestSecondaryArtist = 4096,
    RequestAdvanced = 8192,
    RequestView = 16384,
    AutoApproveSecondary = 32768,
    AutoApproveSecondaryAlbum = 65536,
    AutoApproveSecondaryArtist = 131_072,
    /// Seerr `REQUEST_MOVIE`.
    RequestAlbum = 262_144,
    /// Seerr `REQUEST_TV`.
    RequestArtist = 524_288,
    ManageIssues = 1_048_576,
    ViewIssues = 2_097_152,
    CreateIssues = 4_194_304,
    /// Reserved (Seerr watchlist auto-requests).
    AutoRequest = 8_388_608,
    AutoRequestAlbum = 16_777_216,
    AutoRequestArtist = 33_554_432,
    RecentView = 67_108_864,
    /// Reserved (Seerr watchlist).
    WatchlistView = 134_217_728,
    ManageBlocklist = 268_435_456,
    /// New in Cratearr; uses the slot Seerr leaves unused (2^29).
    RequestFallback = 536_870_912,
    ViewBlocklist = 1_073_741_824,
}

impl Permission {
    pub const fn bits(self) -> u32 {
        self as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CheckType {
    #[default]
    And,
    Or,
}

/// Port of Seerr's `hasPermission`, edge cases included:
/// - an empty check (`Permission::None`) is always true,
/// - ADMIN short-circuits every check,
/// - multiple permissions default to `and`.
pub fn has_permission(permissions: &[Permission], value: u32, check: CheckType) -> bool {
    if value & Permission::Admin.bits() != 0 {
        return true;
    }
    match permissions {
        [] => true,
        [single] => single.bits() == 0 || value & single.bits() != 0,
        many => match check {
            CheckType::And => many.iter().all(|p| value & p.bits() != 0),
            CheckType::Or => many.iter().any(|p| value & p.bits() != 0),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Permission::*;

    #[test]
    fn none_is_always_allowed() {
        assert!(has_permission(&[None], 0, CheckType::And));
    }

    #[test]
    fn admin_short_circuits() {
        assert!(has_permission(
            &[ManageSettings],
            Admin.bits(),
            CheckType::And
        ));
        assert!(has_permission(
            &[ManageUsers, Request],
            Admin.bits(),
            CheckType::And
        ));
    }

    #[test]
    fn and_or_semantics() {
        let v = Request.bits() | RequestAlbum.bits();
        assert!(has_permission(&[Request, RequestAlbum], v, CheckType::And));
        assert!(!has_permission(
            &[Request, RequestArtist],
            v,
            CheckType::And
        ));
        assert!(has_permission(&[RequestArtist, Request], v, CheckType::Or));
        assert!(!has_permission(
            &[ManageUsers, ManageIssues],
            v,
            CheckType::Or
        ));
    }

    #[test]
    fn values_fit_signed_32_bit() {
        assert!(ViewBlocklist.bits() < (1u32 << 31));
        assert_eq!(RequestFallback.bits(), 1 << 29);
    }
}
