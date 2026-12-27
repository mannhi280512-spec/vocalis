//! Spike 3: Kiểm chứng API `earshot` v2.0.0 trên khung 16 ms (`FRAME_SIZE = 256` @ 16 kHz).
//!
//! Cách chạy:
//!   cargo run -p core-audio --example spike_earshot -- [wav_16k_mono_i16]

use std::env;
use std::process::ExitCode;

use earshot::{Detector, FRAME_SIZE, SAMPLE_RATE};

fn main() -> ExitCode {
    println!("earshot v2 constants: SAMPLE_RATE={SAMPLE_RATE}, FRAME_SIZE={FRAME_SIZE} (16 ms)");

    let mut detector = Detector::default_boxed();

    // 1. Kiểm tra 20 khung im lặng tuyệt đối (320 ms).
    let silence = [0_i16; FRAME_SIZE];
    let mut silence_voice_frames = 0usize;
    let mut max_silence_prob = 0.0_f32;
    for _ in 0..20 {
        let score = detector.predict(&silence[..]);
        if score.is_voice() {
            silence_voice_frames += 1;
        }
        max_silence_prob = max_silence_prob.max(score.as_f32());
    }
    println!(
        "Silence test (20 frames): voice_frames={silence_voice_frames}, max_prob={max_silence_prob:.4}"
    );

    // 2. Nếu truyền WAV 16kHz mono i16, chạy detector trên toàn bộ khung.
    if let Some(wav_path) = env::args().nth(1) {
        detector.reset();
        let mut reader = match hound::WavReader::open(&wav_path) {
            Ok(r) => r,
            Err(err) => {
                eprintln!("Failed to open WAV {wav_path}: {err}");
                return ExitCode::FAILURE;
            }
        };
        let spec = reader.spec();
        if spec.channels != 1 || spec.sample_rate != 16_000 || spec.bits_per_sample != 16 {
            eprintln!(
                "Expected 16kHz mono 16-bit PCM WAV, got {} Hz, {} ch, {} bits",
                spec.sample_rate, spec.channels, spec.bits_per_sample
            );
            return ExitCode::FAILURE;
        }
        let samples: Vec<i16> = match reader.samples::<i16>().collect::<Result<Vec<_>, _>>() {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to read WAV samples: {err}");
                return ExitCode::FAILURE;
            }
        };
        let mut total_frames = 0usize;
        let mut voice_frames = 0usize;
        let mut max_prob = 0.0_f32;
        for chunk in samples.as_chunks::<FRAME_SIZE>().0 {
            total_frames += 1;
            let score = detector.predict(chunk.as_slice());
            if score.is_voice() {
                voice_frames += 1;
            }
            max_prob = max_prob.max(score.as_f32());
        }
        println!(
            "WAV test ({wav_path}): total_frames={total_frames}, voice_frames={voice_frames}, max_prob={max_prob:.4}"
        );
    }

    ExitCode::SUCCESS
}
