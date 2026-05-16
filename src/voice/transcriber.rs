use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct TranscribeResult {
    pub text: String,
    pub language: Option<String>,
    pub duration_ms: u64,
}

pub struct Transcriber {
    binary: String,
    model_path: PathBuf,
    language: String,
}

impl Transcriber {
    pub fn new(binary: impl Into<String>, model_path: PathBuf, language: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            model_path,
            language: language.into(),
        }
    }

    /// Default: try to find whisper.cpp binary automatically
    pub fn detect() -> Option<Self> {
        let candidates = ["whisper-cpp", "whisper", "main"];
        for bin in &candidates {
            if which_binary(bin) {
                let model = dirs::home_dir()
                    .unwrap_or_default()
                    .join(".whisper")
                    .join("models")
                    .join("ggml-base.en.bin");
                return Some(Self::new(*bin, model, "en"));
            }
        }
        None
    }

    /// Transcribe a WAV file. Calls whisper.cpp subprocess.
    pub async fn transcribe(&self, wav_path: &Path) -> Result<TranscribeResult> {
        let start = std::time::Instant::now();

        let output = Command::new(&self.binary)
            .arg("-m")
            .arg(&self.model_path)
            .arg("-f")
            .arg(wav_path)
            .arg("-l")
            .arg(&self.language)
            .arg("--output-txt")
            .arg("-np") // no progress
            .arg("-nt") // no timestamps
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await?;

        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let duration_ms = start.elapsed().as_millis() as u64;

        Ok(TranscribeResult {
            text,
            language: Some(self.language.clone()),
            duration_ms,
        })
    }

    pub fn is_available(&self) -> bool {
        self.model_path.exists() && which_binary(&self.binary)
    }
}

fn which_binary(name: &str) -> bool {
    std::process::Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
