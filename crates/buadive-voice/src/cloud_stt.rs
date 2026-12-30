//! Cloud OpenAI-compatible speech-to-text (`/audio/transcriptions`) client.
//!
//! Works with OpenAI (`whisper-1`, `gpt-4o-mini-transcribe`, `gpt-4o-transcribe`),
//! Groq (`whisper-large-v3-turbo`), Fireworks, Together, or any OpenAI-compatible endpoint.

use anyhow::{anyhow, Context, Result};
use buadive_core::CloudSttConfig;
use std::time::Duration;

const SAMPLE_RATE: u32 = 16_000;
/// Ignore ultra-short clicks/pops under 150 ms.
const MIN_SAMPLES: usize = 2_400;
/// Cap a single utterance at 60 seconds (16 kHz mono -> ~1.92 MB WAV).
const MAX_SAMPLES: usize = 16_000 * 60;

pub struct CloudSttEngine {
    url: String,
    api_key: String,
    model: String,
    language: Option<String>,
    host_label: String,
    client: reqwest::Client,
    rt: tokio::runtime::Runtime,
    pcm: Vec<f32>,
}

impl CloudSttEngine {
    pub fn new(cfg: &CloudSttConfig) -> Result<Self> {
        let api_key = cfg.api_key.trim().to_string();
        if api_key.is_empty() {
            return Err(anyhow!(
                "Cloud Speech API key is empty. Add your API key in Settings → Voice."
            ));
        }
        let url = cfg.transcriptions_url();
        let model = cfg.resolved_model().to_string();
        let language = cfg.resolved_language().map(ToOwned::to_owned);
        let host_label = short_host_label(cfg.resolved_base_url());

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .build()
            .context("failed to build HTTP client for Cloud STT")?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("failed to create tokio runtime for Cloud STT")?;

        Ok(Self {
            url,
            api_key,
            model,
            language,
            host_label,
            client,
            rt,
            pcm: Vec::with_capacity(32_000),
        })
    }

    pub fn backend_label(&self) -> String {
        format!("{} ({})", self.model, self.host_label)
    }

    pub fn begin_stream(&mut self) -> Result<()> {
        self.pcm.clear();
        Ok(())
    }

    pub fn feed_voiced(&mut self, samples: &[f32], _voiced: bool) -> Result<String> {
        if self.pcm.len() < MAX_SAMPLES {
            let remaining = MAX_SAMPLES - self.pcm.len();
            let take = samples.len().min(remaining);
            self.pcm.extend_from_slice(&samples[..take]);
        }
        // Cloud STT sends one complete utterance on finalize() to avoid excessive API calls.
        Ok(String::new())
    }

    pub fn finalize(&mut self) -> Result<String> {
        if self.pcm.len() < MIN_SAMPLES {
            self.pcm.clear();
            return Ok(String::new());
        }
        let wav = encode_wav_16k_mono(&self.pcm);
        self.pcm.clear();

        let boundary = "----buadive-cloud-stt-boundary-7f9a3c2e";
        let body = build_multipart_body(
            boundary,
            &wav,
            &self.model,
            self.language.as_deref(),
        );
        let content_type = format!("multipart/form-data; boundary={boundary}");

        let url = self.url.clone();
        let api_key = self.api_key.clone();
        let client = self.client.clone();

        let text = self.rt.block_on(async move {
            let resp = client
                .post(&url)
                .bearer_auth(&api_key)
                .header(reqwest::header::CONTENT_TYPE, content_type)
                .body(body)
                .send()
                .await
                .with_context(|| format!("Cloud STT request failed ({url})"))?;

            let status = resp.status();
            let raw = resp
                .text()
                .await
                .context("failed to read Cloud STT response body")?;

            if !status.is_success() {
                let snippet: String = raw.chars().take(240).collect();
                return Err(anyhow!("Cloud STT HTTP {status}: {snippet}"));
            }

            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(t) = json.get("text").and_then(|v| v.as_str()) {
                    return Ok(t.trim().to_string());
                }
            }
            Ok(raw.trim().to_string())
        })?;

        Ok(text)
    }

    pub fn reset(&mut self) {
        self.pcm.clear();
    }
}

fn short_host_label(base_url: &str) -> String {
    let stripped = base_url
        .trim()
        .strip_prefix("https://")
        .or_else(|| base_url.trim().strip_prefix("http://"))
        .unwrap_or(base_url.trim());
    let host = stripped.split('/').next().unwrap_or("cloud");
    if host.is_empty() {
        "cloud".to_string()
    } else {
        host.to_string()
    }
}

/// Encodes 16 kHz mono f32 PCM samples (`-1.0..=1.0`) into a standard 16-bit PCM WAV file.
pub fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");

    // fmt chunk
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample

    // data chunk
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm_i16 = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&pcm_i16.to_le_bytes());
    }
    out
}

/// Builds a `multipart/form-data` payload for OpenAI-compatible `/audio/transcriptions`.
pub fn build_multipart_body(
    boundary: &str,
    wav_bytes: &[u8],
    model: &str,
    language: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);

    // file part
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(b"\r\n");

    // model part
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"model\"\r\n\r\n");
    body.extend_from_slice(model.as_bytes());
    body.extend_from_slice(b"\r\n");

    // response_format part
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"response_format\"\r\n\r\n");
    body.extend_from_slice(b"json\r\n");

    // optional language hint
    if let Some(lang) = language.map(str::trim).filter(|s| !s.is_empty()) {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Disposition: form-data; name=\"language\"\r\n\r\n");
        body.extend_from_slice(lang.as_bytes());
        body.extend_from_slice(b"\r\n");
    }

    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_16k_mono_wav_header() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -1.0, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 8);
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
        assert_eq!(data_len, 8);
    }

    #[test]
    fn builds_multipart_with_optional_language() {
        let wav = encode_wav_16k_mono(&[0.0; 16]);
        let body = build_multipart_body("bnd", &wav, "whisper-large-v3-turbo", Some("bn"));
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"file\"; filename=\"audio.wav\""));
        assert!(text.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo"));
        assert!(text.contains("name=\"language\"\r\n\r\nbn"));
        assert!(text.ends_with("--bnd--\r\n"));
    }

    #[test]
    fn resolves_openai_and_custom_urls() {
        let mut cfg = CloudSttConfig::default();
        assert_eq!(
            cfg.transcriptions_url(),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        cfg.base_url = "https://api.groq.com/openai/v1/".into();
        assert_eq!(
            cfg.transcriptions_url(),
            "https://api.groq.com/openai/v1/audio/transcriptions"
        );
        cfg.base_url = "https://example.com/v1/audio/transcriptions".into();
        assert_eq!(
            cfg.transcriptions_url(),
            "https://example.com/v1/audio/transcriptions"
        );
    }

    #[test]
    fn rejects_empty_api_key() {
        let cfg = CloudSttConfig {
            enabled: true,
            ..Default::default()
        };
        assert!(CloudSttEngine::new(&cfg).is_err());
    }
}
