//! Custom vocabulary routes
//!
//! Endpoints:
//! - POST /vocabularies - Create custom vocabulary
//! - GET /vocabularies - List custom vocabularies
//! - GET /vocabularies/{id} - Get vocabulary details
//! - DELETE /vocabularies/{id} - Delete vocabulary

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
};

use crate::handlers;
use crate::middleware::auth::AuthenticatedUser;
use crate::state::AppState;
use voicegate_common::{ApiError, CustomVocabularyRequest};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/vocabularies", post(create_vocabulary))
        .route("/vocabularies", get(list_vocabularies))
        .route("/vocabularies/{id}", get(get_vocabulary))
        .route("/vocabularies/{id}", delete(delete_vocabulary))
}

/// POST /vocabularies - Create custom vocabulary
async fn create_vocabulary(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Json(request): Json<CustomVocabularyRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::vocabularies::create_vocabulary(&state, &user.tenant_id, request)
        .await
        .map(|vocab| (StatusCode::OK, Json(vocab)))
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(e.into())))
}

/// GET /vocabularies - List custom vocabularies
async fn list_vocabularies(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::vocabularies::list_vocabularies(&state, &user.tenant_id)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())))
}

/// GET /vocabularies/{id} - Get vocabulary details
async fn get_vocabulary(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Path(vocab_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::vocabularies::get_vocabulary(&state, &user.tenant_id, &vocab_id)
        .await
        .map(Json)
        .map_err(|e| match e {
            voicegate_common::VoicegateError::NotFound(_) => {
                (StatusCode::NOT_FOUND, Json(e.into()))
            }
            _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())),
        })
}

/// DELETE /vocabularies/{id} - Delete vocabulary
async fn delete_vocabulary(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
    Path(vocab_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::vocabularies::delete_vocabulary(&state, &user.tenant_id, &vocab_id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(|e| match e {
            voicegate_common::VoicegateError::NotFound(_) => {
                (StatusCode::NOT_FOUND, Json(e.into()))
            }
            _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())),
        })
}
