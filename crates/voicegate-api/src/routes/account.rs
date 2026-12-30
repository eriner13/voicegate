//! Account routes
//!
//! Endpoints:
//! - GET /account - Get account information

use std::sync::Arc;

use axum::{Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::get};

use crate::handlers;
use crate::middleware::auth::AuthenticatedUser;
use crate::state::AppState;
use voicegate_common::ApiError;

pub fn router() -> Router<Arc<AppState>> {
    Router::new().route("/account", get(get_account))
}

/// GET /account - Get account information
async fn get_account(
    State(state): State<Arc<AppState>>,
    user: AuthenticatedUser,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiError>)> {
    handlers::account::get_account(&state, &user.tenant_id)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(e.into())))
}
