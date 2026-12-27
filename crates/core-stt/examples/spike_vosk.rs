//! Spike 1: Kiểm chứng Vosk runtime grammar trên small model (`vosk-model-small-vn-0.4` / `en-us`).
//!
//! Cách chạy:
//!   cargo run -p core-stt --example spike_vosk -- <model_dir> <wav_16k_mono_i16> <phrase1,phrase2,[unk]>

use std::env;
use std::process::ExitCode;
use std::time::Instant;

use vosk::{LogLevel, Model, Recognizer, set_log_level};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 4 {
        eprintln!(
            "Usage: spike_vosk <model_dir> <wav_16k_mono_i16> <comma_separated_grammar_phrases>"
        );
        return ExitCode::FAILURE;
    }

    let model_dir = &args[1];
    let wav_path = &args[2];
    let grammar: Vec<String> = args[3]
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    set_log_level(LogLevel::Error);

    let t0 = Instant::now();
    let Some(mut model) = Model::new(model_dir) else {
        eprintln!("Failed to load Vosk model from {model_dir}");
        return ExitCode::FAILURE;
    };
    println!("Loaded Vosk model in {} ms", t0.elapsed().as_millis());

    // Kiểm tra OOV từng từ trong grammar bằng vosk_model_find_word.
    for phrase in &grammar {
        if phrase == "[unk]" {
            continue;
        }
        for word in phrase.split_whitespace() {
            if model.find_word(word).is_none() {
                eprintln!("WARNING: OOV word in grammar: '{word}' (from '{phrase}')");
            }
        }
    }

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
    let samples: Vec<i16> = match reader.samples::<i16>().collect::<Result<Vec<_>, _>>() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed to read WAV samples: {err}");
            return ExitCode::FAILURE;
        }
    };

    let Some(mut rec) = Recognizer::new_with_grammar(&model, 16_000.0, &grammar) else {
        eprintln!("Failed to create Vosk recognizer with grammar");
        return ExitCode::FAILURE;
    };
    rec.set_words(true);

    let t_decode = Instant::now();
    for chunk in samples.chunks(3200) {
        if let Err(err) = rec.accept_waveform(chunk) {
            eprintln!("accept_waveform error: {err}");
            return ExitCode::FAILURE;
        }
    }
    let final_res = rec.final_result();
    let elapsed_ms = t_decode.elapsed().as_millis();

    match final_res {
        vosk::CompleteResult::Single(single) => {
            let mean_conf = if single.result.is_empty() {
                0.0
            } else {
                single.result.iter().map(|w| w.conf).sum::<f32>() / single.result.len() as f32
            };
            println!("Grammar: {grammar:?}");
            println!("Final text: {:?}", single.text);
            println!("Mean conf:  {mean_conf:.3}");
            println!("Words:      {:?}", single.result);
            println!("Decode ms:  {elapsed_ms}");
        }
        other => {
            println!("Unexpected multiple result: {other:?}");
        }
    }

    ExitCode::SUCCESS
}
