//! Job management routes
//!
//! Endpoints:
//! - POST /jobs - Submit a transcription job
//! - GET /jobs - List all jobs
//! - GET /jobs/{id} - Get job details
//! - DELETE /jobs/{id} - Delete a job

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
};
use serde::Deserialize;

use crate::handlers;
use crate::middleware::auth::AuthenticatedUser;
use crate::state::AppState;
use voicegate_common::{ApiError, JobSubmitRequest};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/jobs", post(submit_job))
        .route("/jobs", get(list_jobs))
        .route("/jobs/{id}", get(get_job))
        .route("/jobs/{id}", delete(delete_job))
}

/// Query parameters for listing jobs
#[derive(Debug, Deserialize)]
pub struct ListJobsQuery {
    #[serde(default = "default_limit")]
    pub limit: u32,
    pub starting_after: Option<String>,
}

fn default_limit() -> u32 {
    100
}

/// POST /jobs - Submit a transcription job
async fn submit_job(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Json(request): Json<JobSubmitRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    // Check rate limits with Control Plane
    let limit_check = state
        .control
        .check_rate_limits(&user.tenant_id, "job_submit", None)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Failed to check rate limits");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(ApiError::new(
                    "service_unavailable",
                    "Rate limit service unavailable",
                )),
            )
        })?;

    if !limit_check.allowed {
        let msg = limit_check
            .reason
            .unwrap_or_else(|| "Rate limit exceeded".to_string());
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiError::new("rate_limited", &msg)),
        ));
    }

    handlers::jobs::submit_job(&state, &user.tenant_id, request)
        .await
        .map(|job| (StatusCode::OK, Json(job)))
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(e.into())))
}

/// GET /jobs - List all jobs
async fn list_jobs(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Query(query): Query<ListJobsQuery>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::jobs::list_jobs(
        &state,
        &user.tenant_id,
        query.limit,
        query.starting_after.as_deref(),
    )
    .await
    .map(Json)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())))
}

/// GET /jobs/{id} - Get job details
async fn get_job(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::jobs::get_job(&state, &user.tenant_id, &job_id)
        .await
        .map(Json)
        .map_err(|e| match e {
            voicegate_common::VoicegateError::NotFound(_) => {
                (StatusCode::NOT_FOUND, Json(e.into()))
            }
            _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())),
        })
}

/// DELETE /jobs/{id} - Delete a job
async fn delete_job(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Path(job_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::jobs::delete_job(&state, &user.tenant_id, &job_id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(|e| match e {
            voicegate_common::VoicegateError::NotFound(_) => {
                (StatusCode::NOT_FOUND, Json(e.into()))
            }
            voicegate_common::VoicegateError::Conflict(_) => (StatusCode::CONFLICT, Json(e.into())),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())),
        })
}
