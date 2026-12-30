//! Rate limit check endpoint
//!
//! Checks if a tenant can perform an action based on rate limits.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use super::AppState;

/// Request to check rate limits
#[derive(Debug, Deserialize)]
pub struct CheckLimitsRequest {
    pub tenant_id: String,
    pub action: String,
    #[serde(default)]
    pub estimated_duration_seconds: Option<f64>,
}

/// Response from rate limit check
#[derive(Debug, Serialize)]
pub struct CheckLimitsResponse {
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<i32>,
}

/// Check if an action is allowed based on rate limits
pub async fn check_limits(
    State(state): State<AppState>,
    Json(request): Json<CheckLimitsRequest>,
) -> Result<Json<CheckLimitsResponse>, StatusCode> {
    // Get rate limits for tenant
    let limits = match state.db.get_rate_limits(&request.tenant_id) {
        Ok(Some(l)) => l,
        Ok(None) => {
            // No rate limits configured - allow by default
            return Ok(Json(CheckLimitsResponse {
                allowed: true,
                reason: None,
                retry_after_seconds: None,
            }));
        }
        Err(e) => {
            tracing::error!(error = %e, "Database error checking rate limits");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    // Check based on action type
    match request.action.as_str() {
        "job_submit" => {
            // Check max audio duration if estimated duration provided
            if let Some(duration) = request.estimated_duration_seconds
                && duration > limits.max_audio_duration_seconds as f64
            {
                return Ok(Json(CheckLimitsResponse {
                    allowed: false,
                    reason: Some(format!(
                        "Audio duration ({:.0}s) exceeds maximum allowed ({}s)",
                        duration, limits.max_audio_duration_seconds
                    )),
                    retry_after_seconds: None,
                }));
            }

            // TODO: Implement actual rate limiting with Redis/sliding window
            // For now, just allow based on configured limits
            Ok(Json(CheckLimitsResponse {
                allowed: true,
                reason: None,
                retry_after_seconds: None,
            }))
        }

        "stream_connect" => {
            // TODO: Track concurrent streams in Redis
            // For now, allow based on plan
            Ok(Json(CheckLimitsResponse {
                allowed: true,
                reason: None,
                retry_after_seconds: None,
            }))
        }

        _ => {
            // Unknown action - allow by default
            tracing::warn!(action = %request.action, "Unknown rate limit action");
            Ok(Json(CheckLimitsResponse {
                allowed: true,
                reason: None,
                retry_after_seconds: None,
            }))
        }
    }
}
