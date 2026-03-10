use async_trait::async_trait;
use serde_json::json;
use tracing::{debug, info};

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Voice I/O tool — Speech-to-Text (STT) and Text-to-Speech (TTS).
///
/// STT: Uses Whisper API via provider or local `whisper.cpp` CLI.
/// TTS: Uses system `espeak`/`say` or writes SSML for external TTS APIs.
pub struct VoiceTool {
    /// Whisper model size for local STT (tiny, base, small, medium, large).
    whisper_model: String,
    /// TTS engine: "system", "espeak", "say"
    tts_engine: String,
}

impl VoiceTool {
    pub fn new(whisper_model: Option<String>, tts_engine: Option<String>) -> Self {
        Self {
            whisper_model: whisper_model.unwrap_or_else(|| "base".to_string()),
            tts_engine: tts_engine.unwrap_or_else(detect_tts_engine),
        }
    }
}

/// Detect available TTS engine on the system.
fn detect_tts_engine() -> String {
    let candidates = [
        ("espeak-ng", "espeak-ng"),
        ("espeak", "espeak"),
        ("say", "say"),
    ];
    for (bin, name) in &candidates {
        if let Ok(output) = std::process::Command::new("which").arg(bin).output() {
            if output.status.success() {
                return name.to_string();
            }
        }
    }
    "none".to_string()
}

/// Check if whisper CLI (whisper.cpp main binary) is available.
fn find_whisper_cli() -> Option<String> {
    let candidates = ["whisper-cpp", "whisper", "main"];
    for name in &candidates {
        if let Ok(output) = std::process::Command::new("which").arg(name).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
        }
    }
    None
}

#[async_trait]
impl Tool for VoiceTool {
    fn name(&self) -> &str {
        "voice"
    }

    fn description(&self) -> &str {
        "Voice I/O: transcribe audio files (STT) or synthesize speech from text (TTS). \
         Actions: transcribe (audio file → text), speak (text → audio file), list_engines."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["transcribe", "speak", "list_engines"],
                    "description": "Voice operation to perform"
                },
                "file": {
                    "type": "string",
                    "description": "Path to audio file (for 'transcribe') or output path (for 'speak')"
                },
                "text": {
                    "type": "string",
                    "description": "Text to speak (for 'speak')"
                },
                "language": {
                    "type": "string",
                    "description": "Language code (e.g., 'en', 'es') for transcription"
                }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let action = arguments
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'action'"))?;

        match action {
            "transcribe" => {
                let file = arguments
                    .get("file")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'file' for transcribe"))?;

                let language = arguments
                    .get("language")
                    .and_then(|v| v.as_str())
                    .unwrap_or("en");

                self.transcribe(file, language).await
            }
            "speak" => {
                let text = arguments
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'text' for speak"))?;

                let output = arguments
                    .get("file")
                    .and_then(|v| v.as_str())
                    .unwrap_or("/tmp/anandclaw_tts.wav");

                self.speak(text, output).await
            }
            "list_engines" => {
                let whisper = find_whisper_cli();
                let tts = &self.tts_engine;

                Ok(ToolResult {
                    success: true,
                    output: format!(
                        "STT: {}\nTTS: {}",
                        whisper
                            .as_deref()
                            .unwrap_or("not found (install whisper.cpp)"),
                        if tts == "none" {
                            "not found (install espeak-ng)"
                        } else {
                            tts
                        }
                    ),
                    data: Some(json!({
                        "stt_engine": whisper,
                        "tts_engine": tts,
                        "whisper_model": self.whisper_model,
                    })),
                })
            }
            _ => Ok(ToolResult {
                success: false,
                output: format!(
                    "Unknown voice action: '{}'. Supported: transcribe, speak, list_engines.",
                    action
                ),
                data: None,
            }),
        }
    }
}

impl VoiceTool {
    /// Transcribe an audio file using whisper.cpp CLI.
    async fn transcribe(&self, file: &str, language: &str) -> anyhow::Result<ToolResult> {
        let path = std::path::Path::new(file);
        if !path.exists() {
            return Ok(ToolResult {
                success: false,
                output: format!("Audio file not found: {}", file),
                data: None,
            });
        }

        let whisper = match find_whisper_cli() {
            Some(w) => w,
            None => {
                return Ok(ToolResult {
                    success: false,
                    output:
                        "whisper.cpp not found. Install whisper-cpp or whisper.cpp main binary."
                            .to_string(),
                    data: None,
                });
            }
        };

        debug!(file = %file, model = %self.whisper_model, "Transcribing audio");

        // Convert to WAV 16kHz mono if needed (whisper.cpp expects this format)
        let wav_file = if file.ends_with(".wav") {
            file.to_string()
        } else {
            let tmp = format!("/tmp/anandclaw_stt_{}.wav", uuid::Uuid::new_v4());
            let ffmpeg = tokio::process::Command::new("ffmpeg")
                .args(["-i", file, "-ar", "16000", "-ac", "1", "-y", &tmp])
                .output()
                .await;

            match ffmpeg {
                Ok(out) if out.status.success() => tmp,
                _ => {
                    return Ok(ToolResult {
                        success: false,
                        output: "ffmpeg not available for audio conversion. Use a .wav file."
                            .to_string(),
                        data: None,
                    });
                }
            }
        };

        let output = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            tokio::process::Command::new(&whisper)
                .args([
                    "-m",
                    &format!(
                        "{}/.local/share/whisper.cpp/ggml-{}.bin",
                        std::env::var("HOME").unwrap_or_default(),
                        self.whisper_model
                    ),
                    "-f",
                    &wav_file,
                    "-l",
                    language,
                    "--no-timestamps",
                    "--output-txt",
                ])
                .output(),
        )
        .await;

        match output {
            Ok(Ok(out)) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();

                if out.status.success() {
                    // whisper.cpp prints transcription to stdout
                    let text = stdout.trim().to_string();
                    info!(chars = text.len(), "Transcription complete");
                    Ok(ToolResult {
                        success: true,
                        output: if text.is_empty() {
                            "(No speech detected)".to_string()
                        } else {
                            text
                        },
                        data: None,
                    })
                } else {
                    Ok(ToolResult {
                        success: false,
                        output: format!("Whisper error: {}", stderr),
                        data: None,
                    })
                }
            }
            Ok(Err(e)) => Ok(ToolResult {
                success: false,
                output: format!("Failed to run whisper: {}", e),
                data: None,
            }),
            Err(_) => Ok(ToolResult {
                success: false,
                output: "Transcription timed out (120s).".to_string(),
                data: None,
            }),
        }
    }

    /// Synthesize speech from text using the configured TTS engine.
    async fn speak(&self, text: &str, output_path: &str) -> anyhow::Result<ToolResult> {
        if self.tts_engine == "none" {
            return Ok(ToolResult {
                success: false,
                output: "No TTS engine found. Install espeak-ng or espeak.".to_string(),
                data: None,
            });
        }

        debug!(engine = %self.tts_engine, chars = text.len(), "Synthesizing speech");

        let result = match self.tts_engine.as_str() {
            "espeak-ng" | "espeak" => {
                tokio::process::Command::new(&self.tts_engine)
                    .args(["-w", output_path, text])
                    .output()
                    .await
            }
            "say" => {
                // macOS 'say' command
                tokio::process::Command::new("say")
                    .args(["-o", output_path, "--data-format=LEI16@16000", text])
                    .output()
                    .await
            }
            _ => {
                return Ok(ToolResult {
                    success: false,
                    output: format!("Unsupported TTS engine: {}", self.tts_engine),
                    data: None,
                });
            }
        };

        match result {
            Ok(out) if out.status.success() => {
                let size = std::fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
                Ok(ToolResult {
                    success: true,
                    output: format!("Speech saved to {} ({} bytes)", output_path, size),
                    data: Some(json!({
                        "path": output_path,
                        "size": size,
                        "engine": self.tts_engine,
                    })),
                })
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                Ok(ToolResult {
                    success: false,
                    output: format!("TTS failed: {}", stderr),
                    data: None,
                })
            }
            Err(e) => Ok(ToolResult {
                success: false,
                output: format!("Failed to run TTS engine: {}", e),
                data: None,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_tts_engine() {
        // Just ensure it doesn't panic
        let engine = detect_tts_engine();
        assert!(!engine.is_empty());
    }

    #[test]
    fn test_find_whisper_cli() {
        // May or may not find whisper — just ensure no panic
        let _ = find_whisper_cli();
    }
}
