//! Custom vocabulary handlers

use aws_sdk_s3::primitives::ByteStream;

use crate::state::AppState;
use voicegate_common::{
    CustomVocabulary, CustomVocabularyRequest, VocabularyMetadata, VoicegateError,
};

/// Create a new custom vocabulary
pub async fn create_vocabulary(
    state: &AppState,
    tenant_id: &str,
    request: CustomVocabularyRequest,
) -> Result<CustomVocabulary, VoicegateError> {
    // Validate request
    if request.phrases.is_empty() {
        return Err(VoicegateError::BadRequest(
            "At least one phrase is required".to_string(),
        ));
    }
    if request.phrases.len() > 50 {
        return Err(VoicegateError::BadRequest(
            "Maximum 50 phrases allowed".to_string(),
        ));
    }

    // Create vocabulary
    let mut vocabulary = CustomVocabulary::new(request.phrases, request.metadata);
    vocabulary.complete(); // Vocabularies are immediately ready (no async processing needed)

    // Create metadata
    let metadata = VocabularyMetadata {
        vocabulary: vocabulary.clone(),
        tenant_id: tenant_id.to_string(),
    };

    // Store in S3
    let metadata_json = serde_json::to_string(&metadata)
        .map_err(|e| VoicegateError::Internal(format!("Failed to serialize vocabulary: {}", e)))?;

    let key = format!("vocabularies/{}.json", vocabulary.id);
    state
        .s3
        .put_object()
        .bucket(&state.config.storage.bucket)
        .key(&key)
        .body(ByteStream::from(metadata_json.into_bytes()))
        .content_type("application/json")
        .send()
        .await
        .map_err(|e| VoicegateError::Storage(format!("Failed to store vocabulary: {}", e)))?;

    tracing::info!(
        vocab_id = %vocabulary.id,
        tenant_id = %tenant_id,
        phrases_count = vocabulary.phrases.len(),
        "Vocabulary created"
    );

    Ok(vocabulary)
}

/// List vocabularies for a tenant
pub async fn list_vocabularies(
    state: &AppState,
    tenant_id: &str,
) -> Result<Vec<CustomVocabulary>, VoicegateError> {
    let prefix = "vocabularies/";

    let response = state
        .s3
        .list_objects_v2()
        .bucket(&state.config.storage.bucket)
        .prefix(prefix)
        .send()
        .await
        .map_err(|e| VoicegateError::Storage(format!("Failed to list vocabularies: {}", e)))?;

    let mut vocabularies = Vec::new();

    if let Some(contents) = response.contents {
        for object in contents {
            if let Some(key) = object.key
                && key.ends_with(".json")
                && let Ok(metadata) = get_vocabulary_metadata(state, &key).await
                && metadata.tenant_id == tenant_id
            {
                vocabularies.push(metadata.vocabulary);
            }
        }
    }

    Ok(vocabularies)
}

/// Get a specific vocabulary
pub async fn get_vocabulary(
    state: &AppState,
    tenant_id: &str,
    vocab_id: &str,
) -> Result<CustomVocabulary, VoicegateError> {
    let key = format!("vocabularies/{}.json", vocab_id);
    let metadata = get_vocabulary_metadata(state, &key).await?;

    if metadata.tenant_id != tenant_id {
        return Err(VoicegateError::NotFound(format!(
            "Vocabulary {} not found",
            vocab_id
        )));
    }

    Ok(metadata.vocabulary)
}

/// Delete a vocabulary
pub async fn delete_vocabulary(
    state: &AppState,
    tenant_id: &str,
    vocab_id: &str,
) -> Result<(), VoicegateError> {
    // Verify ownership
    let key = format!("vocabularies/{}.json", vocab_id);
    let metadata = get_vocabulary_metadata(state, &key).await?;

    if metadata.tenant_id != tenant_id {
        return Err(VoicegateError::NotFound(format!(
            "Vocabulary {} not found",
            vocab_id
        )));
    }

    // Delete from S3
    state
        .s3
        .delete_object()
        .bucket(&state.config.storage.bucket)
        .key(&key)
        .send()
        .await
        .map_err(|e| VoicegateError::Storage(format!("Failed to delete vocabulary: {}", e)))?;

    tracing::info!(vocab_id = %vocab_id, tenant_id = %tenant_id, "Vocabulary deleted");

    Ok(())
}

/// Helper to fetch vocabulary metadata from S3
async fn get_vocabulary_metadata(
    state: &AppState,
    key: &str,
) -> Result<VocabularyMetadata, VoicegateError> {
    let response = state
        .s3
        .get_object()
        .bucket(&state.config.storage.bucket)
        .key(key)
        .send()
        .await
        .map_err(|e| VoicegateError::NotFound(format!("Vocabulary not found: {}", e)))?;

    let body = response
        .body
        .collect()
        .await
        .map_err(|e| VoicegateError::Storage(format!("Failed to read vocabulary: {}", e)))?;

    let metadata: VocabularyMetadata = serde_json::from_slice(&body.into_bytes())
        .map_err(|e| VoicegateError::Internal(format!("Failed to parse vocabulary: {}", e)))?;

    Ok(metadata)
}
