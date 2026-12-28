use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crate::vad::{VAD_FRAME_MS, VAD_FRAME_SAMPLES};

/// Cấu hình cho bộ cắt đoạn tiếng nói (`Segmenter`).
#[derive(Debug, Clone, Copy)]
pub struct SegmenterConfig {
    pub preroll_ms: u32,
    pub hangover_ms: u32,
    pub min_speech_ms: u32,
    pub max_speech_ms: u32,
}

impl Default for SegmenterConfig {
    fn default() -> Self {
        Self {
            preroll_ms: 300,
            hangover_ms: 500,
            min_speech_ms: 250,
            max_speech_ms: 15_000,
        }
    }
}

/// Sự kiện sinh ra từ `Segmenter` sau mỗi khung VAD.
#[derive(Debug, Clone)]
pub enum SegmentEvent {
    SpeechStart {
        t: Instant,
        /// Các mẫu pre-roll + khung mở đầu để đẩy ngay vào Vosk.
        initial_frames: Arc<[i16]>,
    },
    Frames(Arc<[i16]>),
    SpeechEnd {
        t: Instant,
        /// Toàn bộ đoạn tiếng nói (đã gồm pre-roll) gửi cho Whisper / finalization.
        utterance: Arc<[i16]>,
        /// Thời lượng phần tiếng nói thực tế (không tính đuôi hangover).
        speech_ms: u32,
    },
    /// Đoạn quá ngắn (< `min_speech_ms`) bị hủy.
    DiscardedShort,
}

/// Bộ cắt đoạn tiếng nói theo ADR-02:
/// - Giữ `preroll_ms` âm thanh trước khi phát hiện tiếng nói (tránh mất âm đầu).
/// - Giữ `hangover_ms` sau khi im lặng mới chốt `SpeechEnd`.
/// - Loại bỏ tiếng lách tách ngắn hơn `min_speech_ms`.
/// - Cắt cưỡng bức khi vượt `max_speech_ms` (15 s).
pub struct Segmenter {
    cfg: SegmenterConfig,
    preroll: VecDeque<i16>,
    preroll_max_samples: usize,
    in_speech: bool,
    utterance: Vec<i16>,
    speech_frames: u32,
    silence_frames: u32,
    total_frames: u32,
}

impl Segmenter {
    #[must_use]
    pub fn new(cfg: SegmenterConfig) -> Self {
        let preroll_frames = cfg.preroll_ms.div_ceil(VAD_FRAME_MS) as usize;
        let preroll_max_samples = preroll_frames * VAD_FRAME_SAMPLES;
        Self {
            cfg,
            preroll: VecDeque::with_capacity(preroll_max_samples + VAD_FRAME_SAMPLES),
            preroll_max_samples,
            in_speech: false,
            utterance: Vec::with_capacity(16_000 * 4),
            speech_frames: 0,
            silence_frames: 0,
            total_frames: 0,
        }
    }

    pub fn set_config(&mut self, cfg: SegmenterConfig) {
        self.cfg = cfg;
        let preroll_frames = cfg.preroll_ms.div_ceil(VAD_FRAME_MS) as usize;
        self.preroll_max_samples = preroll_frames * VAD_FRAME_SAMPLES;
        while self.preroll.len() > self.preroll_max_samples {
            self.preroll.pop_front();
        }
    }

    #[must_use]
    pub fn is_in_speech(&self) -> bool {
        self.in_speech
    }

    /// Xử lý 1 khung 16 ms (`frame_i16`) kèm kết quả VAD `is_speech`.
    pub fn push_frame(
        &mut self,
        frame_i16: &[i16],
        is_speech: bool,
        now: Instant,
    ) -> Option<SegmentEvent> {
        let hangover_frames = self.cfg.hangover_ms.div_ceil(VAD_FRAME_MS).max(1);
        let min_frames = self.cfg.min_speech_ms.div_ceil(VAD_FRAME_MS).max(1);
        let max_frames = self
            .cfg
            .max_speech_ms
            .div_ceil(VAD_FRAME_MS)
            .max(min_frames);

        if !self.in_speech {
            if is_speech {
                self.in_speech = true;
                self.utterance.clear();
                self.utterance.extend(self.preroll.iter().copied());
                self.utterance.extend_from_slice(frame_i16);
                self.preroll.clear();
                self.speech_frames = 1;
                self.silence_frames = 0;
                self.total_frames = 1;

                return Some(SegmentEvent::SpeechStart {
                    t: now,
                    initial_frames: Arc::from(self.utterance.as_slice()),
                });
            }

            // Đang im lặng: lưu vòng pre-roll.
            self.preroll.extend(frame_i16.iter().copied());
            while self.preroll.len() > self.preroll_max_samples {
                self.preroll.pop_front();
            }
            return None;
        }

        // Đang trong đoạn tiếng nói.
        self.utterance.extend_from_slice(frame_i16);
        self.total_frames += 1;

        if is_speech {
            self.speech_frames += 1;
            self.silence_frames = 0;
        } else {
            self.silence_frames += 1;
        }

        let hit_hangover = self.silence_frames >= hangover_frames;
        let hit_max = self.total_frames >= max_frames;

        if hit_hangover || hit_max {
            let speech_frames = self.speech_frames;
            self.in_speech = false;
            self.speech_frames = 0;
            self.silence_frames = 0;
            self.total_frames = 0;

            if speech_frames < min_frames {
                self.utterance.clear();
                return Some(SegmentEvent::DiscardedShort);
            }

            let utt: Arc<[i16]> = Arc::from(self.utterance.as_slice());
            self.utterance.clear();
            return Some(SegmentEvent::SpeechEnd {
                t: now,
                utterance: utt,
                speech_ms: speech_frames * VAD_FRAME_MS,
            });
        }

        Some(SegmentEvent::Frames(Arc::from(frame_i16)))
    }

    pub fn reset(&mut self) {
        self.preroll.clear();
        self.utterance.clear();
        self.in_speech = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
        self.total_frames = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_preroll_and_emits_speech_end_after_hangover() {
        let mut seg = Segmenter::new(SegmenterConfig {
            preroll_ms: 64,    // 4 frames
            hangover_ms: 48,   // 3 frames
            min_speech_ms: 64, // 4 frames
            max_speech_ms: 1000,
        });
        let now = Instant::now();
        let preroll_frame = [7_i16; VAD_FRAME_SAMPLES];
        let speech_frame = [42_i16; VAD_FRAME_SAMPLES];
        let silence_frame = [0_i16; VAD_FRAME_SAMPLES];

        for _ in 0..5 {
            assert!(seg.push_frame(&preroll_frame, false, now).is_none());
        }

        // Khung tiếng nói đầu tiên kèm 4 khung pre-roll = 5 khung.
        let ev = seg.push_frame(&speech_frame, true, now).unwrap();
        match ev {
            SegmentEvent::SpeechStart { initial_frames, .. } => {
                assert_eq!(initial_frames.len(), 5 * VAD_FRAME_SAMPLES);
                assert_eq!(initial_frames[0], 7);
                assert_eq!(*initial_frames.last().unwrap(), 42);
            }
            other => panic!("expected SpeechStart, got {other:?}"),
        }

        // Thêm 4 khung tiếng nói -> tổng 5 khung (>= 4 min_frames)
        for _ in 0..4 {
            assert!(matches!(
                seg.push_frame(&speech_frame, true, now),
                Some(SegmentEvent::Frames(_))
            ));
        }

        // 2 khung im lặng chưa đủ hangover
        assert!(matches!(
            seg.push_frame(&silence_frame, false, now),
            Some(SegmentEvent::Frames(_))
        ));
        assert!(matches!(
            seg.push_frame(&silence_frame, false, now),
            Some(SegmentEvent::Frames(_))
        ));

        // Khung im lặng thứ 3 -> SpeechEnd
        let end = seg.push_frame(&silence_frame, false, now).unwrap();
        match end {
            SegmentEvent::SpeechEnd {
                utterance,
                speech_ms,
                ..
            } => {
                assert_eq!(speech_ms, 5 * VAD_FRAME_MS);
                assert_eq!(utterance.len(), (4 + 5 + 3) * VAD_FRAME_SAMPLES);
            }
            other => panic!("expected SpeechEnd, got {other:?}"),
        }
    }

    #[test]
    fn discards_short_blip_below_min_speech() {
        let mut seg = Segmenter::new(SegmenterConfig {
            preroll_ms: 32,
            hangover_ms: 32,
            min_speech_ms: 160, // 10 frames
            max_speech_ms: 1000,
        });
        let now = Instant::now();
        let frame = [100_i16; VAD_FRAME_SAMPLES];

        assert!(matches!(
            seg.push_frame(&frame, true, now),
            Some(SegmentEvent::SpeechStart { .. })
        ));
        assert!(matches!(
            seg.push_frame(&frame, false, now),
            Some(SegmentEvent::Frames(_))
        ));
        assert!(matches!(
            seg.push_frame(&frame, false, now),
            Some(SegmentEvent::DiscardedShort)
        ));
    }

    #[test]
    fn forces_cut_at_max_speech_duration() {
        let mut seg = Segmenter::new(SegmenterConfig {
            preroll_ms: 0,
            hangover_ms: 500,
            min_speech_ms: 32,
            max_speech_ms: 80, // 5 frames
        });
        let now = Instant::now();
        let frame = [100_i16; VAD_FRAME_SAMPLES];

        assert!(matches!(
            seg.push_frame(&frame, true, now),
            Some(SegmentEvent::SpeechStart { .. })
        ));
        for _ in 0..3 {
            assert!(matches!(
                seg.push_frame(&frame, true, now),
                Some(SegmentEvent::Frames(_))
            ));
        }
        assert!(matches!(
            seg.push_frame(&frame, true, now),
            Some(SegmentEvent::SpeechEnd { .. })
        ));
        assert!(!seg.is_in_speech());
    }
}
