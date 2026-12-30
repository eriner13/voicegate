//! Account handlers

use crate::state::AppState;
use voicegate_common::{Account, AccountPlan, VoicegateError};

/// Get account information
pub async fn get_account(state: &AppState, tenant_id: &str) -> Result<Account, VoicegateError> {
    // In production, this would fetch from SQLite control plane
    // For now, return mock data based on tenant_id

    // Check local sled cache first
    let cache_key = format!("account:{}", tenant_id);
    if let Ok(Some(data)) = state.cache.get(&cache_key)
        && let Ok(account) = serde_json::from_slice::<Account>(&data)
    {
        return Ok(account);
    }

    // Fetch from S3 (simulating control plane)
    let key = format!("accounts/{}.json", tenant_id);

    match state
        .s3
        .get_object()
        .bucket(&state.config.storage.bucket)
        .key(&key)
        .send()
        .await
    {
        Ok(response) => {
            let body =
                response.body.collect().await.map_err(|e| {
                    VoicegateError::Storage(format!("Failed to read account: {}", e))
                })?;

            let account: Account = serde_json::from_slice(&body.into_bytes())
                .map_err(|e| VoicegateError::Internal(format!("Failed to parse account: {}", e)))?;

            // Cache in sled
            if let Ok(json) = serde_json::to_vec(&account) {
                let _ = state.cache.insert(&cache_key, json);
            }

            Ok(account)
        }
        Err(_) => {
            // Return default account for demo purposes
            // In production, this would be an error
            let account = Account::new(
                format!("{}@example.com", tenant_id),
                3600, // 60 minutes in seconds
                3600, // default balance: 60 minutes
                AccountPlan::Free,
            );
            Ok(account)
        }
    }
}
