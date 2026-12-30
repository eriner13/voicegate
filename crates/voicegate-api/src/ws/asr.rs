//! ASR session for WebSocket streaming

use std::sync::Arc;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::state::AppState;
use crate::ws::audio::{AudioFormat, SampleFormat};
use voicegate_common::{Element, ElementType, StreamMessage};

/// Streaming ASR session
pub struct AsrSession {
    /// Session ID
    session_id: String,

    /// Language code
    language: String,

    /// Audio format
    audio_format: AudioFormat,

    /// Accumulated audio buffer (raw bytes from client)
    #[allow(dead_code)] // for the tinyasr streaming path (#19)
    audio_buffer: Vec<u8>,

    /// Accumulated f32 samples (resampled to 16kHz mono)
    samples_buffer: Vec<f32>,

    /// Current position in seconds
    position: f64,

    /// Samples processed
    samples_processed: u64,

    /// Whisper context (shared across sessions)
    whisper_ctx: Option<Arc<WhisperContext>>,

    /// Last transcribed text (for partial updates)
    last_text: String,

    /// Detected language (set during auto-detection)
    detected_language: Option<String>,
}

impl AsrSession {
    /// Create a new ASR session
    pub async fn new(
        state: &AppState,
        language: &str,
        audio_format: AudioFormat,
    ) -> Result<Self, String> {
        let session_id = uuid::Uuid::new_v4().to_string();

        tracing::debug!(
            session_id = %session_id,
            language = %language,
            sample_rate = audio_format.sample_rate,
            channels = audio_format.channels,
            "Creating ASR session"
        );

        // Try to load Whisper model
        let model_path = &state.config.asr.model_path;
        let whisper_ctx = if std::path::Path::new(model_path).exists() {
            let ctx_params = WhisperContextParameters::default();
            match WhisperContext::new_with_params(model_path, ctx_params) {
                Ok(ctx) => {
                    tracing::info!(session_id = %session_id, "Whisper model loaded for streaming");
                    Some(Arc::new(ctx))
                }
                Err(e) => {
                    tracing::warn!(
                        session_id = %session_id,
                        error = %e,
                        "Failed to load Whisper model, streaming will return empty results"
                    );
                    None
                }
            }
        } else {
            tracing::warn!(
                session_id = %session_id,
                model_path = %model_path,
                "Whisper model not found, streaming will return empty results"
            );
            None
        };

        Ok(Self {
            session_id,
            language: language.to_string(),
            audio_format,
            audio_buffer: Vec::new(),
            samples_buffer: Vec::new(),
            position: 0.0,
            samples_processed: 0,
            whisper_ctx,
            last_text: String::new(),
            detected_language: None,
        })
    }

    /// Convert raw audio bytes to f32 samples and resample to 16kHz mono
    fn process_raw_audio(&self, audio_data: &[u8]) -> Vec<f32> {
        let _bytes_per_sample = match self.audio_format.format {
            SampleFormat::S16LE | SampleFormat::S16BE => 2,
            SampleFormat::F32LE | SampleFormat::F32BE => 4,
        };

        let mut samples: Vec<f32> = Vec::new();

        // Convert bytes to f32 samples
        match self.audio_format.format {
            SampleFormat::S16LE => {
                for chunk in audio_data.chunks_exact(2) {
                    let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
                    samples.push(sample as f32 / 32768.0);
                }
            }
            SampleFormat::S16BE => {
                for chunk in audio_data.chunks_exact(2) {
                    let sample = i16::from_be_bytes([chunk[0], chunk[1]]);
                    samples.push(sample as f32 / 32768.0);
                }
            }
            SampleFormat::F32LE => {
                for chunk in audio_data.chunks_exact(4) {
                    let sample = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    samples.push(sample);
                }
            }
            SampleFormat::F32BE => {
                for chunk in audio_data.chunks_exact(4) {
                    let sample = f32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    samples.push(sample);
                }
            }
        }

        // Convert to mono if stereo
        let mono_samples = if self.audio_format.channels > 1 {
            samples
                .chunks(self.audio_format.channels as usize)
                .map(|chunk| chunk.iter().sum::<f32>() / chunk.len() as f32)
                .collect()
        } else {
            samples
        };

        // Resample to 16kHz if needed
        if self.audio_format.sample_rate != 16000 {
            self.resample(&mono_samples, self.audio_format.sample_rate)
        } else {
            mono_samples
        }
    }

    /// Simple linear interpolation resampling
    fn resample(&self, samples: &[f32], source_rate: u32) -> Vec<f32> {
        let target_rate = 16000u32;
        let ratio = target_rate as f64 / source_rate as f64;
        let new_len = (samples.len() as f64 * ratio) as usize;
        let mut resampled = Vec::with_capacity(new_len);

        for i in 0..new_len {
            let src_idx = i as f64 / ratio;
            let idx0 = src_idx.floor() as usize;
            let idx1 = (idx0 + 1).min(samples.len().saturating_sub(1));
            let frac = src_idx - idx0 as f64;

            if idx0 < samples.len() {
                let sample = samples[idx0] * (1.0 - frac as f32)
                    + samples.get(idx1).copied().unwrap_or(0.0) * frac as f32;
                resampled.push(sample);
            }
        }

        resampled
    }

    /// Process an audio chunk
    pub async fn process_chunk(
        &mut self,
        audio_data: &[u8],
    ) -> Result<Option<StreamMessage>, String> {
        // Convert and accumulate samples
        let new_samples = self.process_raw_audio(audio_data);
        let samples_count = new_samples.len();
        self.samples_buffer.extend(new_samples);
        self.samples_processed += samples_count as u64;

        // Calculate current position (at 16kHz)
        let duration = samples_count as f64 / 16000.0;
        let new_position = self.position + duration;

        // Process in chunks (every 500ms of audio = 8000 samples at 16kHz)
        let chunk_samples = 8000;

        if self.samples_buffer.len() >= chunk_samples {
            let start_ts = self.position;
            self.position = new_position;

            // If no Whisper model, return empty partial
            let ctx = match &self.whisper_ctx {
                Some(ctx) => ctx,
                None => {
                    return Ok(Some(StreamMessage::Partial {
                        ts: start_ts,
                        end_ts: self.position,
                        elements: vec![],
                    }));
                }
            };

            // Run transcription on accumulated samples
            let samples_to_process: Vec<f32> = self.samples_buffer.clone();

            match self.transcribe_samples(ctx, &samples_to_process) {
                Ok((text, detected_lang)) => {
                    // Store detected language if available
                    if detected_lang.is_some() && self.detected_language.is_none() {
                        self.detected_language = detected_lang;
                    }

                    if text != self.last_text && !text.trim().is_empty() {
                        self.last_text = text.clone();

                        let result = StreamMessage::Partial {
                            ts: 0.0,
                            end_ts: self.position,
                            elements: vec![Element {
                                element_type: ElementType::Text,
                                value: text,
                                ts: Some(0.0),
                                end_ts: Some(self.position),
                                confidence: Some(0.85),
                            }],
                        };

                        return Ok(Some(result));
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Transcription error in chunk");
                }
            }
        } else {
            self.position = new_position;
        }

        Ok(None)
    }

    /// Transcribe samples using Whisper
    /// Returns (transcribed_text, detected_language)
    fn transcribe_samples(
        &self,
        ctx: &WhisperContext,
        samples: &[f32],
    ) -> Result<(String, Option<String>), String> {
        let mut state = ctx
            .create_state()
            .map_err(|e| format!("Failed to create state: {}", e))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });

        // Set language
        if self.language != "auto" && !self.language.is_empty() {
            params.set_language(Some(&self.language));
        }

        // Optimize for speed in streaming
        params.set_print_special(false);
        params.set_print_realtime(false);
        params.set_print_progress(false);
        params.set_single_segment(true); // For streaming, single segment is faster

        // Run transcription
        state
            .full(params, samples)
            .map_err(|e| format!("Transcription failed: {}", e))?;

        // Get detected language (only meaningful when auto-detection is used)
        let detected_lang = if self.language == "auto" || self.language.is_empty() {
            state
                .full_lang_id_from_state()
                .ok()
                .and_then(|lang_id| whisper_rs::get_lang_str(lang_id).map(|s| s.to_string()))
        } else {
            None
        };

        // Extract text
        let num_segments = state.full_n_segments().unwrap_or(0);
        let mut text = String::new();

        for i in 0..num_segments {
            if let Ok(segment_text) = state.full_get_segment_text(i) {
                text.push_str(&segment_text);
            }
        }

        Ok((text.trim().to_string(), detected_lang))
    }

    /// Finalize the session and return final result
    pub async fn finalize(&mut self) -> Result<Option<StreamMessage>, String> {
        // Process any remaining audio
        if self.samples_buffer.is_empty() {
            return Ok(Some(StreamMessage::Final {
                ts: 0.0,
                end_ts: self.position,
                elements: vec![],
                detected_language: self.detected_language.clone(),
            }));
        }

        let ctx = match &self.whisper_ctx {
            Some(ctx) => ctx,
            None => {
                self.samples_buffer.clear();
                return Ok(Some(StreamMessage::Final {
                    ts: 0.0,
                    end_ts: self.position,
                    elements: vec![],
                    detected_language: self.detected_language.clone(),
                }));
            }
        };

        // Final transcription of all accumulated audio
        let samples = std::mem::take(&mut self.samples_buffer);

        match self.transcribe_samples(ctx, &samples) {
            Ok((text, detected_lang)) => {
                // Update detected language if we got one
                if detected_lang.is_some() {
                    self.detected_language = detected_lang;
                }

                // Build word-level elements (simplified - just split on spaces)
                let words: Vec<&str> = text.split_whitespace().collect();
                let word_duration = if !words.is_empty() {
                    self.position / words.len() as f64
                } else {
                    0.0
                };

                let elements: Vec<Element> = words
                    .iter()
                    .enumerate()
                    .flat_map(|(idx, word)| {
                        let start = idx as f64 * word_duration;
                        let end = start + word_duration;
                        vec![
                            Element {
                                element_type: ElementType::Text,
                                value: word.to_string(),
                                ts: Some(start),
                                end_ts: Some(end),
                                confidence: Some(0.9),
                            },
                            Element {
                                element_type: ElementType::Punct,
                                value: " ".to_string(),
                                ts: None,
                                end_ts: None,
                                confidence: None,
                            },
                        ]
                    })
                    .collect();

                Ok(Some(StreamMessage::Final {
                    ts: 0.0,
                    end_ts: self.position,
                    elements,
                    detected_language: self.detected_language.clone(),
                }))
            }
            Err(e) => {
                tracing::error!(error = %e, "Final transcription failed");
                Ok(Some(StreamMessage::Final {
                    ts: 0.0,
                    end_ts: self.position,
                    elements: vec![],
                    detected_language: self.detected_language.clone(),
                }))
            }
        }
    }
}

impl Drop for AsrSession {
    fn drop(&mut self) {
        tracing::debug!(
            session_id = %self.session_id,
            samples_processed = self.samples_processed,
            "ASR session dropped"
        );
    }
}
