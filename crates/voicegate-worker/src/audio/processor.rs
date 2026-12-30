//! Audio decoding and preprocessing

use std::io::Cursor;

use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Audio processor for decoding and resampling
pub struct AudioProcessor {
    /// Target sample rate (Whisper requires 16kHz)
    target_sample_rate: u32,
}

impl AudioProcessor {
    pub fn new() -> Self {
        Self {
            target_sample_rate: 16000,
        }
    }

    /// Process audio data and return 16kHz mono f32 samples
    pub fn process(&self, audio_data: &[u8]) -> anyhow::Result<Vec<f32>> {
        // Detect audio format from magic bytes
        let format = self.detect_format(audio_data)?;

        tracing::debug!(
            format = ?format,
            size = audio_data.len(),
            "Processing audio"
        );

        // Create a cursor for reading the audio data
        let cursor = Cursor::new(audio_data.to_vec());
        let mss = MediaSourceStream::new(Box::new(cursor), Default::default());

        // Set up format hint based on detected format
        let mut hint = Hint::new();
        match format {
            AudioFormat::Wav => hint.with_extension("wav"),
            AudioFormat::Mp3 => hint.with_extension("mp3"),
            AudioFormat::Flac => hint.with_extension("flac"),
            AudioFormat::Ogg => hint.with_extension("ogg"),
            AudioFormat::M4a => hint.with_extension("m4a"),
            AudioFormat::Raw => hint.with_extension("raw"),
        };

        // Probe the media source
        let format_opts = FormatOptions::default();
        let metadata_opts = MetadataOptions::default();
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &format_opts, &metadata_opts)
            .map_err(|e| anyhow::anyhow!("Failed to probe audio format: {}", e))?;

        let mut format_reader = probed.format;

        // Find the first audio track
        let track = format_reader
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| anyhow::anyhow!("No audio track found"))?;

        let track_id = track.id;
        let source_sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
        let channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(1) as u8;

        // Create decoder
        let decoder_opts = DecoderOptions::default();
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &decoder_opts)
            .map_err(|e| anyhow::anyhow!("Failed to create decoder: {}", e))?;

        // Decode all packets
        let mut all_samples: Vec<f32> = Vec::new();

        loop {
            let packet = match format_reader.next_packet() {
                Ok(packet) => packet,
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break; // End of stream
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Error reading packet, stopping decode");
                    break;
                }
            };

            // Skip packets from other tracks
            if packet.track_id() != track_id {
                continue;
            }

            // Decode the packet
            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let samples = self.audio_buffer_to_f32(&decoded);
                    all_samples.extend(samples);
                }
                Err(SymphoniaError::DecodeError(e)) => {
                    tracing::warn!(error = %e, "Decode error, skipping packet");
                    continue;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Error decoding packet");
                    break;
                }
            }
        }

        tracing::debug!(
            raw_samples = all_samples.len(),
            source_rate = source_sample_rate,
            channels = channels,
            "Decoded audio"
        );

        // Convert to mono if needed
        let mono_samples = self.to_mono(&all_samples, channels);

        // Resample to target rate if needed
        let resampled = self.resample(&mono_samples, source_sample_rate);

        tracing::debug!(
            final_samples = resampled.len(),
            duration_seconds = resampled.len() as f64 / self.target_sample_rate as f64,
            "Audio processing complete"
        );

        Ok(resampled)
    }

    /// Convert an audio buffer to f32 samples
    fn audio_buffer_to_f32(&self, buffer: &AudioBufferRef) -> Vec<f32> {
        match buffer {
            AudioBufferRef::F32(buf) => {
                // Interleave all channels
                let channels = buf.spec().channels.count();
                let frames = buf.frames();
                let mut samples = Vec::with_capacity(frames * channels);
                for frame in 0..frames {
                    for ch in 0..channels {
                        samples.push(buf.chan(ch)[frame]);
                    }
                }
                samples
            }
            AudioBufferRef::S16(buf) => {
                let channels = buf.spec().channels.count();
                let frames = buf.frames();
                let mut samples = Vec::with_capacity(frames * channels);
                for frame in 0..frames {
                    for ch in 0..channels {
                        // Convert i16 to f32 (-1.0 to 1.0)
                        samples.push(buf.chan(ch)[frame] as f32 / 32768.0);
                    }
                }
                samples
            }
            AudioBufferRef::S32(buf) => {
                let channels = buf.spec().channels.count();
                let frames = buf.frames();
                let mut samples = Vec::with_capacity(frames * channels);
                for frame in 0..frames {
                    for ch in 0..channels {
                        // Convert i32 to f32
                        samples.push(buf.chan(ch)[frame] as f32 / 2147483648.0);
                    }
                }
                samples
            }
            AudioBufferRef::U8(buf) => {
                let channels = buf.spec().channels.count();
                let frames = buf.frames();
                let mut samples = Vec::with_capacity(frames * channels);
                for frame in 0..frames {
                    for ch in 0..channels {
                        // Convert u8 to f32 (centered at 128)
                        samples.push((buf.chan(ch)[frame] as f32 - 128.0) / 128.0);
                    }
                }
                samples
            }
            _ => {
                tracing::warn!("Unsupported audio buffer format, returning empty");
                Vec::new()
            }
        }
    }

    /// Detect audio format from magic bytes
    fn detect_format(&self, data: &[u8]) -> anyhow::Result<AudioFormat> {
        if data.len() < 12 {
            return Err(anyhow::anyhow!("Audio data too short"));
        }

        // Check for WAV (RIFF header)
        if &data[0..4] == b"RIFF" && &data[8..12] == b"WAVE" {
            return Ok(AudioFormat::Wav);
        }

        // Check for MP3 (ID3 tag or frame sync)
        if &data[0..3] == b"ID3" || (data[0] == 0xFF && (data[1] & 0xE0) == 0xE0) {
            return Ok(AudioFormat::Mp3);
        }

        // Check for FLAC
        if &data[0..4] == b"fLaC" {
            return Ok(AudioFormat::Flac);
        }

        // Check for OGG
        if &data[0..4] == b"OggS" {
            return Ok(AudioFormat::Ogg);
        }

        // Check for M4A/AAC (ftyp atom)
        if data.len() >= 8 && &data[4..8] == b"ftyp" {
            return Ok(AudioFormat::M4a);
        }

        // Default to raw PCM
        Ok(AudioFormat::Raw)
    }

    /// Resample audio from source rate to target rate
    fn resample(&self, samples: &[f32], source_rate: u32) -> Vec<f32> {
        if source_rate == self.target_sample_rate {
            return samples.to_vec();
        }

        // Simple linear interpolation resampling
        // In production, use a proper resampler like rubato

        let ratio = self.target_sample_rate as f64 / source_rate as f64;
        let new_len = (samples.len() as f64 * ratio) as usize;
        let mut resampled = Vec::with_capacity(new_len);

        for i in 0..new_len {
            let src_idx = i as f64 / ratio;
            let idx0 = src_idx.floor() as usize;
            let idx1 = (idx0 + 1).min(samples.len() - 1);
            let frac = src_idx - idx0 as f64;

            let sample = samples[idx0] * (1.0 - frac as f32) + samples[idx1] * frac as f32;
            resampled.push(sample);
        }

        resampled
    }

    /// Mix stereo to mono
    fn to_mono(&self, samples: &[f32], channels: u8) -> Vec<f32> {
        if channels == 1 {
            return samples.to_vec();
        }

        let mut mono = Vec::with_capacity(samples.len() / channels as usize);
        for chunk in samples.chunks(channels as usize) {
            let sum: f32 = chunk.iter().sum();
            mono.push(sum / channels as f32);
        }
        mono
    }
}

impl Default for AudioProcessor {
    fn default() -> Self {
        Self::new()
    }
}

/// Supported audio formats
#[derive(Debug, Clone, Copy)]
pub enum AudioFormat {
    Wav,
    Mp3,
    Flac,
    Ogg,
    M4a,
    Raw,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_wav() {
        let wav_header = b"RIFF\x00\x00\x00\x00WAVEfmt ";
        let processor = AudioProcessor::new();
        let format = processor.detect_format(wav_header).unwrap();
        assert!(matches!(format, AudioFormat::Wav));
    }

    #[test]
    fn test_detect_mp3_id3() {
        // A 10-byte ID3v2 header followed by the start of an MPEG frame; real files
        // are always longer than the 12-byte minimum that detect_format checks.
        let mp3_header = b"ID3\x04\x00\x00\x00\x00\x00\x00\xff\xfb";
        let processor = AudioProcessor::new();
        let format = processor.detect_format(mp3_header).unwrap();
        assert!(matches!(format, AudioFormat::Mp3));
    }
}
