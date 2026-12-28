use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use core_common::AudioFault;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat};
use crossbeam_channel::Sender;
use rtrb::{Consumer, Producer, RingBuffer};

use crate::device::select_cpal_input_device;
use crate::error::AudioError;

/// Trait trừu tượng cho nguồn thu âm realtime (ADR-04).
pub trait AudioSource: Send {
    fn start(&mut self) -> Result<(), AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn sample_rate(&self) -> u32;
    fn channels(&self) -> u16;
    fn device_name(&self) -> &str;
}

/// Luồng thu âm WASAPI dùng `cpal` đẩy mẫu mono `f32` vào `rtrb` SPSC lock-free.
pub struct CpalCapture {
    stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
    device_name: String,
    dropped_frames: Arc<AtomicU64>,
}

/// Chuyển lỗi `cpal::Error` thành `AudioError` phân biệt rõ `PrivacyBlocked` và `DeviceUnavailable`.
fn map_cpal_error(err: cpal::Error) -> AudioError {
    match err.kind() {
        ErrorKind::PermissionDenied => AudioError::PrivacyBlocked(err.to_string()),
        ErrorKind::DeviceNotAvailable | ErrorKind::DeviceBusy => {
            AudioError::DeviceUnavailable(err.to_string())
        }
        ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => {
            AudioError::UnsupportedConfig(err.to_string())
        }
        _ => AudioError::Stream(err.to_string()),
    }
}

/// Chuyển lỗi runtime trong callback lỗi sang `AudioFault`.
fn map_cpal_fault(err: cpal::Error) -> AudioFault {
    match err.kind() {
        ErrorKind::PermissionDenied => AudioFault::PrivacyBlocked(err.to_string()),
        ErrorKind::DeviceNotAvailable | ErrorKind::DeviceBusy => {
            AudioFault::DeviceUnavailable(err.to_string())
        }
        _ => AudioFault::StreamError(err.to_string()),
    }
}

/// Hàm xử lý callback âm thanh realtime — **TUYỆT ĐỐI KHÔNG** cấp phát heap, không lock, không log.
///
/// Downmix các kênh interleaved sang mono `f32` ngay trên stack và đẩy vào `rtrb::Producer<f32>`.
/// Nếu ring buffer đầy, tăng bộ đếm `dropped_frames` nguyên tử.
#[inline]
pub fn push_interleaved_to_ring<T, F>(
    data: &[T],
    channels: usize,
    producer: &mut Producer<f32>,
    dropped_frames: &AtomicU64,
    to_f32: F,
) where
    T: Copy,
    F: Fn(T) -> f32,
{
    if channels == 0 {
        return;
    }
    let inv_ch = 1.0_f32 / (channels as f32);
    let mut dropped: u64 = 0;

    if channels == 1 {
        for &sample in data {
            if producer.push(to_f32(sample)).is_err() {
                dropped += 1;
            }
        }
    } else {
        for frame in data.chunks_exact(channels) {
            let mut sum = 0.0_f32;
            for &sample in frame {
                sum += to_f32(sample);
            }
            if producer.push(sum * inv_ch).is_err() {
                dropped += 1;
            }
        }
    }

    if dropped > 0 {
        dropped_frames.fetch_add(dropped, Ordering::Relaxed);
    }
}

impl CpalCapture {
    /// Mở luồng thu âm từ thiết bị chỉ định (hoặc mặc định) và trả về `(CpalCapture, Consumer<f32>)`.
    /// Ring buffer giữ ~2 giây âm thanh mono ở sample rate của thiết bị.
    pub fn open(
        device_id: &str,
        fallback_to_default: bool,
        fault_tx: Sender<AudioFault>,
    ) -> Result<(Self, Consumer<f32>), AudioError> {
        let (device, device_name) = select_cpal_input_device(device_id, fallback_to_default)?;
        let supported = device.default_input_config().map_err(map_cpal_error)?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels();
        let sample_format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();

        // Dung lượng ring buffer: 2 giây mẫu mono @ sample_rate của thiết bị.
        let ring_cap = (sample_rate as usize).saturating_mul(2).max(16_384);
        let (mut producer, consumer) = RingBuffer::<f32>::new(ring_cap);
        let dropped_frames = Arc::new(AtomicU64::new(0));
        let dropped_cb = Arc::clone(&dropped_frames);
        let ch = usize::from(channels).max(1);

        let err_fn = move |err: cpal::Error| {
            let _ = fault_tx.try_send(map_cpal_fault(err));
        };

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _| {
                    push_interleaved_to_ring(data, ch, &mut producer, &dropped_cb, |s| s);
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config,
                move |data: &[i16], _| {
                    push_interleaved_to_ring(data, ch, &mut producer, &dropped_cb, |s| {
                        f32::from(s) / 32768.0
                    });
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                config,
                move |data: &[u16], _| {
                    push_interleaved_to_ring(data, ch, &mut producer, &dropped_cb, |s| {
                        (f32::from(s) - 32768.0) / 32768.0
                    });
                },
                err_fn,
                None,
            ),
            other => {
                return Err(AudioError::UnsupportedConfig(format!(
                    "Sample format không hỗ trợ: {other:?}"
                )));
            }
        }
        .map_err(map_cpal_error)?;

        Ok((
            Self {
                stream,
                sample_rate,
                channels,
                device_name,
                dropped_frames,
            },
            consumer,
        ))
    }

    #[must_use]
    pub fn dropped_frames(&self) -> u64 {
        self.dropped_frames.load(Ordering::Relaxed)
    }
}

impl AudioSource for CpalCapture {
    fn start(&mut self) -> Result<(), AudioError> {
        self.stream.play().map_err(map_cpal_error)
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.stream.pause().map_err(map_cpal_error)
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn device_name(&self) -> &str {
        &self.device_name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_and_tracks_drops_without_panic() {
        let (mut prod, mut cons) = RingBuffer::<f32>::new(3);
        let dropped = AtomicU64::new(0);
        // 5 stereo frames -> 3 fit, 2 dropped
        let stereo = [0.2_f32, 0.4, 0.6, 0.8, -0.5, 0.5, 1.0, 1.0, 0.0, 0.0];
        push_interleaved_to_ring(&stereo, 2, &mut prod, &dropped, |s| s);

        assert_eq!(dropped.load(Ordering::Relaxed), 2);
        assert!((cons.pop().unwrap() - 0.3).abs() < 1e-6);
        assert!((cons.pop().unwrap() - 0.7).abs() < 1e-6);
        assert!((cons.pop().unwrap() - 0.0).abs() < 1e-6);
        assert!(cons.pop().is_err());
    }
}
