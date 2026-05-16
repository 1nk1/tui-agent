#[cfg(feature = "voice")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use anyhow::Result;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct AudioRecorder {
    is_recording: Arc<AtomicBool>,
    output_path: PathBuf,
    sample_rate: u32,
}

impl AudioRecorder {
    pub fn new(output_path: PathBuf) -> Self {
        Self {
            is_recording: Arc::new(AtomicBool::new(false)),
            output_path,
            sample_rate: 16000, // Whisper prefers 16kHz
        }
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording.load(Ordering::Relaxed)
    }

    #[cfg(feature = "voice")]
    pub fn start(&self) -> Result<()> {
        use hound::{WavSpec, WavWriter, SampleFormat};

        let host = cpal::default_host();
        let device = host.default_input_device()
            .ok_or_else(|| anyhow::anyhow!("No input audio device found"))?;

        let config = device.default_input_config()?;
        let sample_rate = self.sample_rate;
        let is_recording = self.is_recording.clone();
        let path = self.output_path.clone();

        is_recording.store(true, Ordering::Relaxed);

        let spec = WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };

        let writer = Arc::new(std::sync::Mutex::new(
            WavWriter::create(&path, spec)?
        ));
        let writer_clone = writer.clone();
        let is_rec_clone = is_recording.clone();

        let stream = device.build_input_stream(
            &config.config(),
            move |data: &[f32], _| {
                if !is_rec_clone.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok(mut w) = writer_clone.lock() {
                    for &sample in data {
                        let s = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        let _ = w.write_sample(s);
                    }
                }
            },
            |err| tracing::error!("Audio input error: {}", err),
            None,
        )?;

        stream.play()?;

        // Stream must be kept alive; store in thread
        std::thread::spawn(move || {
            while is_recording.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            drop(stream);
            if let Ok(w) = writer.lock() {
                drop(w);
            }
        });

        Ok(())
    }

    #[cfg(not(feature = "voice"))]
    pub fn start(&self) -> Result<()> {
        anyhow::bail!("Voice feature not compiled. Rebuild with --features voice")
    }

    pub fn stop(&self) {
        self.is_recording.store(false, Ordering::Relaxed);
    }

    pub fn output_path(&self) -> &PathBuf {
        &self.output_path
    }
}
