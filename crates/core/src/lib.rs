//! Shared domain types for Cratearr: status enums, the permission bitmask,
//! and the HTTP client policy. See docs/03-architecture.md.

pub mod http;
pub mod media;
pub mod permissions;

pub use media::*;
pub use permissions::{CheckType, Permission, has_permission};
