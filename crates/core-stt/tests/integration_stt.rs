//! Kiểm thử tích hợp Phase 1 (cần model Vosk/Whisper và WAV fixture).
//! Chạy bằng:
//!   powershell -ExecutionPolicy Bypass -File .\scripts\gen-fixtures.ps1
//!   cargo test -p core-stt --test integration_stt -- --ignored --nocapture

use std::path::{Path, PathBuf};
use std::time::Instant;

use core_common::{Lang, LangChoice};
use core_stt::{
    CommandRecognizer, DictationEngine, HallucinationConfig, VoskCommandRecognizer, WhisperConfig,
    WhisperDictationEngine, normalize_nfc,
};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/core-stt is 2 levels below workspace root")
        .to_path_buf()
}

fn read_wav_16k_mono(path: &Path) -> Vec<i16> {
    let mut reader = hound::WavReader::open(path)
        .unwrap_or_else(|e| panic!("Không mở được fixture {}: {e}", path.display()));
    let spec = reader.spec();
    assert_eq!(spec.channels, 1);
    assert_eq!(spec.sample_rate, 16_000);
    assert_eq!(spec.bits_per_sample, 16);
    reader
        .samples::<i16>()
        .collect::<Result<Vec<_>, _>>()
        .expect("read samples")
}

#[test]
#[ignore = "Requires Vosk EN model (fetch-deps.ps1) and tests/fixtures/en_wake.wav (gen-fixtures.ps1)"]
fn wake_word_en_detected_under_400ms() {
    let root = workspace_root();
    let model_dir = root.join("models/vosk/vosk-model-small-en-us-0.15");
    let wav_path = root.join("tests/fixtures/en_wake.wav");
    let pcm = read_wav_16k_mono(&wav_path);

    let grammar = vec!["hey computer".to_string(), "[unk]".to_string()];
    let (mut rec, oov) =
        VoskCommandRecognizer::load(Lang::En, &model_dir, &grammar).expect("load Vosk EN model");
    assert!(oov.is_empty(), "Unexpected OOV: {oov:?}");

    let t0 = Instant::now();
    for chunk in pcm.chunks(256) {
        rec.accept_frames(chunk).expect("accept_frames");
    }
    let fin = rec.final_result().expect("final_result");
    let elapsed_ms = t0.elapsed().as_millis();

    println!(
        "Wake EN result: text={:?}, mean_conf={:.3}, elapsed_ms={elapsed_ms}",
        fin.text, fin.mean_conf
    );
    assert_eq!(fin.text, "hey computer");
    assert!(fin.mean_conf >= 0.75, "conf too low: {}", fin.mean_conf);
    assert!(
        elapsed_ms < 400,
        "Vosk wake latency {elapsed_ms} ms >= 400 ms"
    );
}

#[test]
#[ignore = "Requires Whisper model and tests/fixtures/silence_noise.wav (gen-fixtures.ps1)"]
fn silence_noise_never_produces_dictation_text() {
    let root = workspace_root();
    let model_path = root.join("models/whisper/ggml-base-q5_1.bin");
    let wav_path = root.join("tests/fixtures/silence_noise.wav");
    let pcm = read_wav_16k_mono(&wav_path);

    let mut engine = WhisperDictationEngine::new(WhisperConfig {
        model_path,
        threads: 0,
        initial_prompt: String::new(),
        idle_unload_minutes: 10,
        hallucination: HallucinationConfig::default(),
    });
    let res = engine
        .transcribe(&pcm, LangChoice::Vi)
        .expect("transcribe noise");
    println!(
        "Noise dictation result: text={:?}, filtered_out={}, no_speech={:.3}, avg_logprob={:.3}",
        res.text, res.filtered_out, res.no_speech_prob, res.avg_logprob
    );
    assert!(
        res.text.is_empty(),
        "Noise fixture must never emit dictation text, got: {:?}",
        res.text
    );
}

#[test]
#[ignore = "Requires Whisper small-q5_1 and tests/fixtures/vi_cmd.local.wav (ADR-10)"]
fn whisper_vietnamese_5s_nfc_and_rtf() {
    let root = workspace_root();
    let model_path = root.join("models/whisper/ggml-small-q5_1.bin");
    let wav_path = root.join("tests/fixtures/vi_cmd.local.wav");
    let mut pcm = read_wav_16k_mono(&wav_path);
    // Đệm lên đúng 5 giây để đo RTF chuẩn theo AC Phase 1.
    if pcm.len() < 16_000 * 5 {
        pcm.resize(16_000 * 5, 0);
    }

    let mut engine = WhisperDictationEngine::new(WhisperConfig {
        model_path,
        threads: 0,
        initial_prompt: String::new(),
        idle_unload_minutes: 10,
        hallucination: HallucinationConfig::default(),
    });
    let res = engine
        .transcribe(&pcm, LangChoice::Vi)
        .expect("transcribe Vietnamese 5s");
    let rtf = res.decode_secs / res.audio_secs.max(0.01);
    println!(
        "Whisper small-q5_1 VN 5s: text={:?}, decode_secs={:.2}, rtf={:.3}, no_speech={:.3}, avg_logprob={:.3}",
        res.text, res.decode_secs, rtf, res.no_speech_prob, res.avg_logprob
    );
    assert!(!res.text.is_empty(), "Expected non-empty Vietnamese text");
    assert_eq!(res.text, normalize_nfc(&res.text), "Output must be NFC");
}
