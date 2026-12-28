#![deny(unsafe_op_in_unsafe_fn)]

//! Pipeline thu âm WASAPI (`cpal`), downmix/resample 16 kHz mono (`rubato`),
//! VAD 2 tầng (`EnergyGate` + `earshot v2.0.0`), `Segmenter` và `AudioSupervisor`.

pub mod capture;
pub mod device;
pub mod error;
pub mod resample;
pub mod segmenter;
pub mod supervisor;
pub mod vad;

pub use capture::{AudioSource, CpalCapture};
pub use cpal;
pub use device::{CpalDeviceEnumerator, DeviceEnumerator};
pub use earshot;
pub use error::AudioError;
pub use resample::{MonoResampler, TARGET_SAMPLE_RATE};
pub use segmenter::{SegmentEvent, Segmenter, SegmenterConfig};
pub use supervisor::{AudioSupervisor, FeedbackMute, SupervisorConfig, SupervisorControl};
pub use vad::{EarshotVad, EnergyGate, TwoStageVad, VAD_FRAME_MS, VAD_FRAME_SAMPLES, Vad};

/// Thu âm trực tiếp từ micro mặc định trong `duration_secs` giây và trả về PCM 16 kHz mono `i16`
/// (đã qua bộ resample `rubato` chống aliasing). Chỉ dùng cho tiện ích CLI `--record-fixture` (ADR-10).
pub fn record_default_mic_16k_mono(duration_secs: u64) -> Result<Vec<i16>, AudioError> {
    use crossbeam_channel::bounded;
    use std::time::{Duration, Instant};

    let (fault_tx, fault_rx) = bounded(4);
    let (mut capture, mut consumer) = CpalCapture::open("", true, fault_tx)?;
    let mut resampler = MonoResampler::new(capture.sample_rate())?;
    capture.start()?;

    let deadline = Instant::now() + Duration::from_secs(duration_secs);
    let mut raw = Vec::<f32>::with_capacity(4096);
    let mut pcm_16k = Vec::<i16>::with_capacity(16_000 * duration_secs as usize);

    while Instant::now() < deadline {
        if let Ok(fault) = fault_rx.try_recv() {
            return Err(AudioError::Stream(format!("{fault:?}")));
        }
        raw.clear();
        let avail = consumer.slots();
        if avail > 0 {
            if let Ok(chunk) = consumer.read_chunk(avail.min(4096)) {
                let (a, b) = chunk.as_slices();
                raw.extend_from_slice(a);
                raw.extend_from_slice(b);
                chunk.commit_all();
            }
            resampler.process(&raw, &mut pcm_16k)?;
        } else {
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    let _ = capture.stop();
    if pcm_16k.is_empty() {
        return Err(AudioError::PrivacyBlocked(
            "Không thu được mẫu âm thanh nào".to_string(),
        ));
    }
    Ok(pcm_16k)
}
