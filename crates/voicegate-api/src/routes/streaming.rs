//! WebSocket streaming routes
//!
//! Endpoint:
//! - GET /stream - WebSocket streaming transcription

use std::sync::Arc;

use axum::{
    Router,
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;

use crate::state::AppState;
use crate::ws;

pub fn router() -> Router<Arc<AppState>> {
    Router::new().route("/stream", get(websocket_handler))
}

/// Query parameters for streaming
#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    /// API access token
    pub access_token: String,

    /// Audio content type (e.g., audio/x-raw;layout=interleaved;rate=16000;format=S16LE;channels=1)
    pub content_type: String,

    /// ISO 639-1 language code
    #[serde(default = "default_language")]
    pub language: String,

    /// Custom vocabulary ID
    #[allow(dead_code)] // accepted for API-shape compatibility; not used yet
    pub custom_vocabulary_id: Option<String>,
}

fn default_language() -> String {
    "en".to_string()
}

/// WebSocket upgrade handler
async fn websocket_handler(
    State(state): State<Arc<AppState>>,
    Query(query): Query<StreamQuery>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_websocket(state, query, socket))
}

/// Handle WebSocket connection
async fn handle_websocket(state: Arc<AppState>, query: StreamQuery, socket: WebSocket) {
    let (mut sender, mut receiver) = socket.split();

    // Validate access token
    let tenant_id = match ws::auth::validate_token(&state, &query.access_token).await {
        Ok(tenant_id) => tenant_id,
        Err(e) => {
            let _ = sender
                .send(Message::Text(
                    serde_json::to_string(&voicegate_common::StreamMessage::Error {
                        message: format!("Authentication failed: {}", e),
                    })
                    .unwrap()
                    .into(),
                ))
                .await;
            return;
        }
    };

    // Parse audio format
    let audio_format = match ws::audio::parse_content_type(&query.content_type) {
        Ok(format) => format,
        Err(e) => {
            let _ = sender
                .send(Message::Text(
                    serde_json::to_string(&voicegate_common::StreamMessage::Error {
                        message: format!("Invalid content_type: {}", e),
                    })
                    .unwrap()
                    .into(),
                ))
                .await;
            return;
        }
    };

    // Create streaming session
    let session_id = uuid::Uuid::new_v4().to_string();
    tracing::info!(
        session_id = %session_id,
        tenant_id = %tenant_id,
        language = %query.language,
        "Starting streaming session"
    );

    // Send connected message
    let _ = sender
        .send(Message::Text(
            serde_json::to_string(&voicegate_common::StreamMessage::Connected {
                id: session_id.clone(),
            })
            .unwrap()
            .into(),
        ))
        .await;

    // Create ASR session
    let mut asr_session =
        match ws::asr::AsrSession::new(&state, &query.language, audio_format).await {
            Ok(session) => session,
            Err(e) => {
                let _ = sender
                    .send(Message::Text(
                        serde_json::to_string(&voicegate_common::StreamMessage::Error {
                            message: format!("Failed to initialize ASR: {}", e),
                        })
                        .unwrap()
                        .into(),
                    ))
                    .await;
                return;
            }
        };

    // Process audio chunks
    while let Some(msg) = receiver.next().await {
        match msg {
            Ok(Message::Binary(audio_data)) => {
                // Process audio chunk
                match asr_session.process_chunk(&audio_data).await {
                    Ok(Some(result)) => {
                        let _ = sender
                            .send(Message::Text(
                                serde_json::to_string(&result).unwrap().into(),
                            ))
                            .await;
                    }
                    Ok(None) => {
                        // No result yet, continue
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "ASR processing error");
                        let _ = sender
                            .send(Message::Text(
                                serde_json::to_string(&voicegate_common::StreamMessage::Error {
                                    message: format!("ASR error: {}", e),
                                })
                                .unwrap()
                                .into(),
                            ))
                            .await;
                    }
                }
            }
            Ok(Message::Text(text)) => {
                // Handle control messages (e.g., end of stream)
                if text.contains("EOS") {
                    // Finalize transcription
                    if let Ok(Some(final_result)) = asr_session.finalize().await {
                        let _ = sender
                            .send(Message::Text(
                                serde_json::to_string(&final_result).unwrap().into(),
                            ))
                            .await;
                    }
                    break;
                }
            }
            Ok(Message::Close(_)) => {
                tracing::info!(session_id = %session_id, "Client closed connection");
                break;
            }
            Err(e) => {
                tracing::error!(error = %e, "WebSocket error");
                break;
            }
            _ => {}
        }
    }

    tracing::info!(session_id = %session_id, "Streaming session ended");
}
