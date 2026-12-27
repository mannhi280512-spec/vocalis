#![deny(unsafe_op_in_unsafe_fn)]

//! Pipeline thu âm WASAPI (cpal), downmix/resample 16 kHz mono, VAD 2 tầng (`earshot`),
//! segmenter và AudioSupervisor tự khôi phục lỗi micro.

pub use cpal;
pub use earshot;

/// Thu âm trực tiếp từ micro mặc định trong `duration_secs` giây và trả về PCM 16 kHz mono `i16`.
/// Chỉ dùng cho tiện ích CLI `--record-fixture` theo ADR-10.
pub fn record_default_mic_16k_mono(duration_secs: u64) -> Result<Vec<i16>, String> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "Không tìm thấy micro mặc định trên hệ thống".to_string())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Không đọc được cấu hình micro mặc định: {e}"))?;

    let src_rate = supported.sample_rate();
    let channels = supported.channels() as usize;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let mono_buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(
        src_rate as usize * duration_secs as usize,
    )));
    let err_flag: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let buf_clone = Arc::clone(&mono_buf);
    let err_clone = Arc::clone(&err_flag);
    let err_fn = move |err: cpal::Error| {
        if let Ok(mut guard) = err_clone.lock() {
            *guard = Some(err.to_string());
        }
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _| {
                if let Ok(mut out) = buf_clone.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame.iter().copied().sum();
                        out.push(sum / channels as f32);
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |data: &[i16], _| {
                if let Ok(mut out) = buf_clone.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame.iter().map(|&s| f32::from(s) / 32768.0).sum();
                        out.push(sum / channels as f32);
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            config,
            move |data: &[u16], _| {
                if let Ok(mut out) = buf_clone.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame
                            .iter()
                            .map(|&s| (f32::from(s) - 32768.0) / 32768.0)
                            .sum();
                        out.push(sum / channels as f32);
                    }
                }
            },
            err_fn,
            None,
        ),
        other => return Err(format!("Sample format không hỗ trợ: {other:?}")),
    }
    .map_err(|e| format!("Không tạo được audio input stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Không khởi động được stream thu âm: {e}"))?;
    std::thread::sleep(Duration::from_secs(duration_secs));
    drop(stream);

    if let Ok(guard) = err_flag.lock()
        && let Some(msg) = guard.as_ref()
    {
        return Err(format!("Lỗi trong quá trình thu âm: {msg}"));
    }

    let captured = mono_buf
        .lock()
        .map_err(|_| "Mutex bị lỗi khi đọc buffer thu âm".to_string())?;
    if captured.is_empty() {
        return Err("Không thu được mẫu âm thanh nào (kiểm tra quyền micro Windows)".to_string());
    }

    // Resample tuyến tính đơn giản cho tiện ích fixture (Phase 1 sẽ dùng rubato chất lượng cao).
    let out_len = ((captured.len() as u64) * 16_000 / u64::from(src_rate)) as usize;
    let mut pcm_16k = Vec::with_capacity(out_len);
    let ratio = captured.len() as f64 / out_len.max(1) as f64;
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(captured.len() - 1);
        let next = (idx + 1).min(captured.len() - 1);
        let frac = (pos - idx as f64) as f32;
        let sample = captured[idx] * (1.0 - frac) + captured[next] * frac;
        pcm_16k.push((sample.clamp(-1.0, 1.0) * 32767.0) as i16);
    }

    Ok(pcm_16k)
}
