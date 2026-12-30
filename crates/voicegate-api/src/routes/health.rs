//! Health check routes
//!
//! Endpoints:
//! - GET /health - Simple health check
//! - GET /health/ready - Readiness check (all dependencies)
//! - GET /health/live - Liveness check

use std::sync::Arc;

use axum::{Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::get};
use serde::Serialize;

use crate::state::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/health", get(health))
        .route("/health/ready", get(readiness))
        .route("/health/live", get(liveness))
}

/// Health check response
#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    checks: Option<HealthChecks>,
}

/// Individual health checks
#[derive(Serialize)]
struct HealthChecks {
    redis: CheckResult,
    s3: CheckResult,
}

/// Result of a health check
#[derive(Serialize)]
struct CheckResult {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// GET /health - Simple health check
async fn health() -> impl IntoResponse {
    Json(HealthResponse {
        status: "healthy",
        version: voicegate_common::VOICEGATE_VERSION,
        checks: None,
    })
}

/// GET /health/ready - Readiness check (all dependencies)
// axum sends the error tuple as the response itself, so boxing it would not help.
#[allow(clippy::result_large_err)]
async fn readiness(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, Json<HealthResponse>)> {
    let redis_check = check_redis(&state).await;
    let s3_check = check_s3(&state).await;

    let all_healthy = redis_check.status == "healthy" && s3_check.status == "healthy";

    let response = HealthResponse {
        status: if all_healthy { "healthy" } else { "unhealthy" },
        version: voicegate_common::VOICEGATE_VERSION,
        checks: Some(HealthChecks {
            redis: redis_check,
            s3: s3_check,
        }),
    };

    if all_healthy {
        Ok(Json(response))
    } else {
        Err((StatusCode::SERVICE_UNAVAILABLE, Json(response)))
    }
}

/// GET /health/live - Liveness check (is the service running)
async fn liveness() -> impl IntoResponse {
    // Just verify the service is responding
    Json(HealthResponse {
        status: "healthy",
        version: voicegate_common::VOICEGATE_VERSION,
        checks: None,
    })
}

/// Check Redis connectivity
async fn check_redis(state: &AppState) -> CheckResult {
    let start = std::time::Instant::now();

    match redis::cmd("PING")
        .query_async::<String>(&mut state.redis.clone())
        .await
    {
        Ok(_) => CheckResult {
            status: "healthy",
            latency_ms: Some(start.elapsed().as_millis() as u64),
            error: None,
        },
        Err(e) => CheckResult {
            status: "unhealthy",
            latency_ms: None,
            error: Some(e.to_string()),
        },
    }
}

/// Check S3 connectivity
async fn check_s3(state: &AppState) -> CheckResult {
    let start = std::time::Instant::now();

    match state
        .s3
        .head_bucket()
        .bucket(&state.config.storage.bucket)
        .send()
        .await
    {
        Ok(_) => CheckResult {
            status: "healthy",
            latency_ms: Some(start.elapsed().as_millis() as u64),
            error: None,
        },
        Err(e) => CheckResult {
            status: "unhealthy",
            latency_ms: None,
            error: Some(e.to_string()),
        },
    }
}
