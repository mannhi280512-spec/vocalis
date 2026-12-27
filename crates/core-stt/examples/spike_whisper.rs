//! Spike 2: Kiểm chứng build & giải mã `whisper-rs` với model quantized (`ggml-base-q5_1.bin`).
//!
//! Cách chạy:
//!   cargo run -p core-stt --example spike_whisper -- <model_bin> <wav_16k_mono_i16> <lang:vi|en>

use std::env;
use std::process::ExitCode;
use std::time::Instant;

use core_stt::normalize_nfc;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters,
    convert_integer_to_float_audio,
};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 4 {
        eprintln!("Usage: spike_whisper <model_bin> <wav_16k_mono_i16> <lang>");
        return ExitCode::FAILURE;
    }

    let model_path = &args[1];
    let wav_path = &args[2];
    let lang = &args[3];

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    println!(
        "CPU AVX2 detected: {}",
        std::is_x86_feature_detected!("avx2")
    );
    println!("whisper.cpp version: {}", whisper_rs::WHISPER_CPP_VERSION);

    whisper_rs::install_logging_hooks();

    let mut reader = match hound::WavReader::open(wav_path) {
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
    let pcm_i16: Vec<i16> = match reader.samples::<i16>().collect::<Result<Vec<_>, _>>() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed to read WAV samples: {err}");
            return ExitCode::FAILURE;
        }
    };
    let audio_secs = pcm_i16.len() as f32 / 16_000.0;
    let mut pcm_f32 = vec![0.0_f32; pcm_i16.len()];
    if let Err(err) = convert_integer_to_float_audio(&pcm_i16, &mut pcm_f32) {
        eprintln!("Failed to convert audio: {err}");
        return ExitCode::FAILURE;
    }

    let t_load = Instant::now();
    let ctx = match WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
    {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Failed to load Whisper model {model_path}: {err}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "Loaded Whisper model in {} ms",
        t_load.elapsed().as_millis()
    );

    let mut state = match ctx.create_state() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed to create WhisperState: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(4) as i32)
        .unwrap_or(4);
    params.set_n_threads(threads);
    params.set_language(Some(lang.as_str()));
    params.set_no_context(true);
    params.set_single_segment(true);
    params.set_temperature(0.0);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);

    let t_run = Instant::now();
    if let Err(err) = state.full(params, &pcm_f32) {
        eprintln!("Whisper transcription failed: {err}");
        return ExitCode::FAILURE;
    }
    let elapsed_secs = t_run.elapsed().as_secs_f32();
    let rtf = if audio_secs > 0.0 {
        elapsed_secs / audio_secs
    } else {
        0.0
    };

    let mut raw_text = String::new();
    for segment in state.as_iter() {
        let seg_text = segment.to_str_lossy().unwrap_or_default();
        let no_speech = segment.no_speech_probability();
        println!(
            "Segment [{}]: no_speech_prob={no_speech:.3}, text={:?}",
            segment.segment_index(),
            seg_text
        );
        raw_text.push_str(&seg_text);
    }

    let nfc_text = normalize_nfc(raw_text.trim());
    println!("Audio duration: {audio_secs:.2} s");
    println!("Decode time:    {elapsed_secs:.2} s (RTF={rtf:.3}, threads={threads})");
    println!("NFC text:       {nfc_text:?}");
    println!("Is valid NFC:   {}", nfc_text == normalize_nfc(&nfc_text));

    ExitCode::SUCCESS
}
