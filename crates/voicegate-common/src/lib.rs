//! Voicegate Common Library
//!
//! Shared types, models, and utilities for the Voicegate speech-to-text platform.
//!
//! This crate provides:
//! - API models that follow the Rev.ai job API shape
//! - Configuration management
//! - Error types
//! - Serialization utilities (JSON + rkyv for zero-copy)
//! - Control Plane client (with `control-client` feature)

pub mod config;
pub mod models;

#[cfg(feature = "control-client")]
pub mod control_client;

// Re-export commonly used types
pub use config::*;
pub use models::*;

#[cfg(feature = "control-client")]
pub use control_client::{
    AuthValidateResponse, ControlPlaneClient, ControlPlaneError, RateLimitCheckResponse,
    RecordUsageResponse,
};

/// Content types for transcript responses (following the Rev.ai job API shape)
pub mod content_types {
    pub const TRANSCRIPT_JSON: &str = "application/vnd.rev.transcript.v1.0+json";
    pub const PLAIN_TEXT: &str = "text/plain";
    pub const SRT: &str = "application/x-subrip";
    pub const VTT: &str = "text/vtt";
}

/// API version information
pub const API_VERSION: &str = "v1";
pub const VOICEGATE_VERSION: &str = env!("CARGO_PKG_VERSION");
