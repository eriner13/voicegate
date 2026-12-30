//! WebSocket authentication

use crate::state::AppState;

/// Validate access token for WebSocket connection
pub async fn validate_token(_state: &AppState, token: &str) -> Result<String, String> {
    // Same validation as HTTP auth, but for WebSocket query parameter

    if !token.starts_with("voicegate_") {
        return Err("Invalid API key format".to_string());
    }

    let parts: Vec<&str> = token.split('_').collect();
    if parts.len() < 3 {
        return Err("Invalid API key format".to_string());
    }

    let tenant_id = parts[1].to_string();
    if tenant_id.is_empty() {
        return Err("Invalid tenant ID in API key".to_string());
    }

    // In production, verify against SQLite and check rate limits
    // Also check if streaming is enabled for this tenant

    Ok(tenant_id)
}
