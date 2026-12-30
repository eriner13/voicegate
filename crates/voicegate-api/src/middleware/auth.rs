//! Authentication middleware
//!
//! Validates API keys against the Control Plane and extracts tenant information.

use std::sync::Arc;

use axum::{
    Json,
    extract::FromRequestParts,
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};

use voicegate_common::ApiError;

use crate::state::AppState;

/// Authenticated user extracted from request
#[derive(Debug, Clone)]
#[allow(dead_code)] // hosted-era balance fields; removed with the usage-accounting rework (#23)
pub struct AuthenticatedUser {
    pub tenant_id: String,
    pub api_key: String,
    pub plan: String,
    pub balance_seconds: i64,
    pub free_balance_seconds: i64,
}

#[allow(dead_code)] // see #23
impl AuthenticatedUser {
    /// Total available balance (free + paid)
    pub fn total_balance(&self) -> i64 {
        self.balance_seconds + self.free_balance_seconds
    }
}

impl FromRequestParts<Arc<AppState>> for AuthenticatedUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        // Extract Authorization header
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                (StatusCode::UNAUTHORIZED, Json(ApiError::unauthorized())).into_response()
            })?;

        // Parse Bearer token
        let token = auth_header.strip_prefix("Bearer ").ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(ApiError::new(
                    "unauthorized",
                    "Invalid Authorization header format",
                )),
            )
                .into_response()
        })?;

        // Quick format validation before calling Control Plane
        if !token.starts_with("voicegate_") {
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(ApiError::new("unauthorized", "Invalid API key format")),
            )
                .into_response());
        }

        // Validate against Control Plane
        let auth_result = state.control.validate_api_key(token).await.map_err(|e| {
            tracing::error!(error = %e, "Control Plane communication error");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(ApiError::new(
                    "service_unavailable",
                    "Authentication service unavailable",
                )),
            )
                .into_response()
        })?;

        if !auth_result.valid {
            let error_msg = auth_result.error.as_deref().unwrap_or("Invalid API key");
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(ApiError::new("unauthorized", error_msg)),
            )
                .into_response());
        }

        // Extract tenant info from response
        let tenant_id = auth_result.tenant_id.ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError::new(
                    "internal_error",
                    "Missing tenant ID in auth response",
                )),
            )
                .into_response()
        })?;

        Ok(AuthenticatedUser {
            tenant_id,
            api_key: token.to_string(),
            plan: auth_result.plan.unwrap_or_else(|| "free".to_string()),
            balance_seconds: auth_result.balance_seconds.unwrap_or(0),
            free_balance_seconds: auth_result.free_balance_seconds.unwrap_or(0),
        })
    }
}

/// Check if user has sufficient balance for estimated duration
#[allow(dead_code)] // see #23
pub fn check_balance(user: &AuthenticatedUser, estimated_duration: f64) -> Result<(), ApiError> {
    let required = estimated_duration.ceil() as i64;
    if user.total_balance() < required {
        return Err(ApiError::new(
            "insufficient_balance",
            format!(
                "Insufficient balance. Required: {}s, Available: {}s",
                required,
                user.total_balance()
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_authenticated_user_balance() {
        let user = AuthenticatedUser {
            tenant_id: "test".to_string(),
            api_key: "voicegate_test_key".to_string(),
            plan: "free".to_string(),
            balance_seconds: 100,
            free_balance_seconds: 3600,
        };

        assert_eq!(user.total_balance(), 3700);
    }

    #[test]
    fn test_check_balance() {
        let user = AuthenticatedUser {
            tenant_id: "test".to_string(),
            api_key: "voicegate_test_key".to_string(),
            plan: "free".to_string(),
            balance_seconds: 0,
            free_balance_seconds: 60,
        };

        assert!(check_balance(&user, 30.0).is_ok());
        assert!(check_balance(&user, 60.0).is_ok());
        assert!(check_balance(&user, 61.0).is_err());
    }
}
