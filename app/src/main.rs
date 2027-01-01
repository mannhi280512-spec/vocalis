#![deny(unsafe_op_in_unsafe_fn)]

//! Vocalis composition root (`vocalis.exe`).

mod autostart;
mod config_mgr;
mod ipc_server;
mod orchestrator;
mod power;
mod single_instance;
mod state_machine;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use core_audio::{
    AudioSupervisor, CpalDeviceEnumerator, DeviceEnumerator, FeedbackMute, SegmenterConfig,
    SupervisorConfig,
};
use core_common::{AudioEvent, Lang, LangChoice, Settings, VocalisPaths};
use core_nlu::normalize_text;
use core_stt::{
    ArbitrationDecision, CommandFinal, CommandRecognizer, ModelsManifest, VoskCommandRecognizer,
    arbitrate, benchmark_whisper,
};
use crossbeam_channel::bounded;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LangArg {
    Both,
    Vi,
    En,
}

#[derive(Debug, Parser)]
#[command(
    name = "vocalis",
    version,
    about = "Vocalis — Offline Bilingual Voice Control (VI/EN)"
)]
struct Cli {
    /// Chạy chế độ lắng nghe debug (chỉ in sự kiện VAD + STT + độ trễ, không gửi phím/chuột).
    #[arg(long)]
    listen_debug: bool,

    /// Ngôn ngữ lệnh khi chạy --listen-debug (`both`, `vi`, `en`).
    #[arg(long, value_enum, default_value_t = LangArg::Both)]
    lang: LangArg,

    /// Liệt kê các thiết bị micro khả dụng trên hệ thống.
    #[arg(long)]
    list_devices: bool,

    /// Kiểm tra hợp lệ `settings.toml` và `commands.toml` (kể cả từ OOV Vosk) rồi thoát.
    #[arg(long)]
    validate_config: bool,

    /// Chạy tự kiểm tra Phase 3 (mở/đóng Mouse Grid 200 lần kiểm tra rò rỉ GDI & độ trễ < 50 ms) rồi thoát.
    #[arg(long)]
    selftest: bool,

    /// Thu âm mẫu WAV 16 kHz mono 16-bit PCM từ micro mặc định (chỉ ghi khi gọi rõ cờ — ADR-10).
    #[arg(long, value_name = "PATH.WAV")]
    record_fixture: Option<PathBuf>,

    /// Thời lượng thu âm (giây) cho `--record-fixture` (1..=30).
    #[arg(long, default_value_t = 3)]
    seconds: u64,

    /// Chạy micro-benchmark Whisper (5 s mẫu) để đo RTF và gợi ý tier model.
    #[arg(long)]
    bench_whisper: bool,

    /// Đường dẫn WAV 16kHz mono i16 tùy chọn cho `--bench-whisper`.
    #[arg(long, value_name = "PATH.WAV")]
    bench_wav: Option<PathBuf>,

    /// Tier model Whisper cho `--bench-whisper` (vd: `small-q5_1`, `base-q5_1`).
    #[arg(long, default_value = "small-q5_1")]
    whisper_model: String,

    /// Tự động thoát sạch sau số giây chỉ định (dùng cho smoke test / đo CPU & RSS).
    #[arg(long, value_name = "SEC")]
    exit_after: Option<u64>,
}

fn init_logging(paths: &VocalisPaths) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,core_audio=info,core_stt=info,core_input=info"));

    let _ = paths.ensure_dirs();
    let file_appender = tracing_appender::rolling::daily(paths.logs_dir(), "vocalis.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let console_layer = tracing_subscriber::fmt::layer().with_target(true);
    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(non_blocking);

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(console_layer)
        .with(file_layer)
        .try_init();

    Some(guard)
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic payload");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        error!(
            thread = %thread_name,
            location = %location,
            payload = %payload,
            "Vocalis panic captured"
        );
        default_hook(info);
    }));
}

fn main() -> Result<()> {
    ui_overlay::enable_per_monitor_v2();

    let cli = Cli::parse();
    let paths = VocalisPaths::discover().context("Không tìm được thư mục chuẩn Vocalis")?;
    let _log_guard = init_logging(&paths);
    install_panic_hook();

    if cli.selftest {
        return cmd_selftest();
    }

    if cli.list_devices {
        return cmd_list_devices();
    }

    if cli.validate_config {
        return cmd_validate_config(&paths);
    }

    if let Some(out_path) = cli.record_fixture {
        return cmd_record_fixture(&out_path, cli.seconds);
    }

    if cli.bench_whisper {
        return cmd_bench_whisper(&paths, cli.bench_wav.as_deref(), &cli.whisper_model);
    }

    if cli.listen_debug {
        return cmd_listen_debug(&paths, cli.lang, cli.exit_after);
    }

    let user_sid = ipc_server::current_user_sid();
    let _instance_guard = match single_instance::SingleInstanceGuard::acquire(&user_sid) {
        Ok(Some(g)) => g,
        Ok(None) => {
            info!("Another Vocalis instance is already running; sending OpenSettings over IPC");
            if let Err(err) = ipc_server::notify_running_instance_open_settings(&user_sid) {
                warn!(error = %err, "Failed to notify running instance to open Settings");
            }
            return Ok(());
        }
        Err(err) => {
            warn!(error = %err, "SingleInstanceGuard failed; continuing startup");
            // Tiếp tục khởi chạy thay vì kẹt người dùng.
            return orchestrator::run_engine(&paths, cli.exit_after, &user_sid);
        }
    };

    orchestrator::run_engine(&paths, cli.exit_after, &user_sid)
}

fn cmd_selftest() -> Result<()> {
    use ui_overlay::{AgentEffectStyle, StatusBarState, UiCmd, UiRuntime, UiSpawnOptions};

    let (ev_tx, _ev_rx) = bounded(16);
    let runtime = UiRuntime::spawn(
        UiSpawnOptions {
            initial_status: StatusBarState::default(),
            agent_fx_style: AgentEffectStyle::default(),
            beep_enabled: false,
            tts_enabled: false,
            feedback_volume: 0.0,
            enable_tray: false,
            caretaker_hotkey: String::new(),
        },
        ev_tx,
    )?;
    let (reply_tx, reply_rx) = bounded(1);
    runtime.handle().send(UiCmd::RunSelfTest {
        cycles: 200,
        reply: reply_tx,
    })?;
    let report = reply_rx
        .recv_timeout(Duration::from_secs(30))
        .context("SelfTest timed out")?;
    runtime.stop();

    println!(
        "SelfTest Grid ({} cycles): GDI before={}, after={} (delta={}), first_show={:.2}ms, max_show={:.2}ms",
        report.cycles,
        report.gdi_before,
        report.gdi_after,
        report.gdi_after as i64 - report.gdi_before as i64,
        report.first_show_ms,
        report.max_show_ms
    );

    if report.gdi_after > report.gdi_before + 2 {
        bail!(
            "Phát hiện rò rỉ GDI object: trước={}, sau={}",
            report.gdi_before,
            report.gdi_after
        );
    }
    if report.first_show_ms >= 50.0 {
        bail!(
            "Độ trễ hiện Mouse Grid lần đầu {:.2} ms >= 50 ms",
            report.first_show_ms
        );
    }
    println!("SelfTest PASSED!");
    Ok(())
}

fn cmd_validate_config(paths: &VocalisPaths) -> Result<()> {
    config_mgr::ensure_default_files(paths)?;
    let bundle = config_mgr::try_load_bundle(paths).map_err(|e| anyhow::anyhow!(e))?;
    println!(
        "Config OK: {} lệnh hợp lệ, {} cảnh báo cấu trúc.",
        bundle.commands.len(),
        bundle.issues.len()
    );
    for issue in &bundle.issues {
        println!("  [WARN] {issue:?}");
    }
    Ok(())
}

fn cmd_list_devices() -> Result<()> {
    let enumerator = CpalDeviceEnumerator;
    let devices = enumerator
        .list_input_devices()
        .context("Không thể liệt kê thiết bị thu âm")?;
    if devices.is_empty() {
        println!("Không tìm thấy micro nào trên hệ thống.");
        return Ok(());
    }
    for dev in devices {
        let marker = if dev.is_default { " [DEFAULT]" } else { "" };
        println!("- {}{marker}\n  id: {}", dev.name, dev.id);
    }
    Ok(())
}

fn cmd_record_fixture(out_path: &Path, seconds: u64) -> Result<()> {
    if seconds == 0 || seconds > 30 {
        bail!("--seconds phải trong khoảng 1..=30");
    }

    println!(
        "Đang thu âm {seconds} giây từ micro mặc định (rubato 16 kHz mono i16) -> {} ...",
        out_path.display()
    );
    let pcm = core_audio::record_default_mic_16k_mono(seconds).map_err(|e| anyhow::anyhow!(e))?;

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(out_path, spec)
        .with_context(|| format!("Không tạo được file WAV {}", out_path.display()))?;
    for sample in &pcm {
        writer.write_sample(*sample)?;
    }
    writer.finalize()?;
    println!(
        "Đã lưu {} mẫu ({:.2} s @ 16 kHz mono i16) tại {}",
        pcm.len(),
        pcm.len() as f32 / 16_000.0,
        out_path.display()
    );
    Ok(())
}

fn cmd_bench_whisper(paths: &VocalisPaths, wav: Option<&Path>, tier: &str) -> Result<()> {
    let model_path = ModelsManifest::resolve_whisper_path(paths, tier).with_context(|| {
        format!("Không tìm thấy model Whisper '{tier}' trong thư mục models/whisper")
    })?;

    let pcm: Vec<i16> = if let Some(wav_path) = wav {
        let mut reader = hound::WavReader::open(wav_path)
            .with_context(|| format!("Không mở được WAV {}", wav_path.display()))?;
        let spec = reader.spec();
        if spec.channels != 1 || spec.sample_rate != 16_000 || spec.bits_per_sample != 16 {
            bail!(
                "Yêu cầu WAV 16 kHz mono 16-bit PCM, nhận {} Hz {} ch {} bit",
                spec.sample_rate,
                spec.channels,
                spec.bits_per_sample
            );
        }
        let mut samples = reader.samples::<i16>().collect::<Result<Vec<_>, _>>()?;
        if samples.len() < 16_000 * 5 {
            samples.resize(16_000 * 5, 0);
        }
        samples
    } else {
        (0..16_000 * 5)
            .map(|i| {
                let s = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 16_000.0).sin() * 0.05;
                (s * 32767.0) as i16
            })
            .collect()
    };

    let report = benchmark_whisper(&model_path, &pcm, LangChoice::Vi, 0)?;
    info!(
        model = %report.model_name,
        audio_secs = report.audio_secs,
        decode_secs = report.decode_secs,
        rtf = report.rtf,
        recommended_tier = report.recommended_tier,
        "Whisper micro-benchmark completed"
    );
    println!(
        "Benchmark {}: audio={:.2}s, decode={:.2}s, RTF={:.3} -> gợi ý tier: {}",
        report.model_name,
        report.audio_secs,
        report.decode_secs,
        report.rtf,
        report.recommended_tier
    );
    Ok(())
}

fn cmd_listen_debug(
    paths: &VocalisPaths,
    lang_arg: LangArg,
    exit_after: Option<u64>,
) -> Result<()> {
    let settings = Settings::load_from_path(&paths.settings_file()).unwrap_or_default();

    let langs: Vec<Lang> = match lang_arg {
        LangArg::Both => vec![Lang::Vi, Lang::En],
        LangArg::Vi => vec![Lang::Vi],
        LangArg::En => vec![Lang::En],
    };

    let wake_vi = vec!["máy tính ơi".to_string(), "[unk]".to_string()];
    let wake_en = vec!["hey computer".to_string(), "[unk]".to_string()];

    let mut recognizers: Vec<VoskCommandRecognizer> = Vec::new();
    for lang in langs {
        let model_dir = ModelsManifest::resolve_vosk_path(paths, lang).with_context(|| {
            format!(
                "Không tìm thấy model Vosk cho {:?}. Chạy scripts/fetch-deps.ps1 trước.",
                lang
            )
        })?;
        let grammar = match lang {
            Lang::Vi => &wake_vi,
            Lang::En => &wake_en,
        };
        let (rec, oov) = VoskCommandRecognizer::load(lang, &model_dir, grammar)?;
        if !oov.is_empty() {
            warn!(?lang, ?oov, "Wake grammar has OOV words");
        }
        info!(?lang, model = %model_dir.display(), "Loaded Vosk recognizer (Sleeping wake grammar)");
        recognizers.push(rec);
    }

    let (audio_tx, audio_rx) = bounded::<AudioEvent>(64);
    let feedback_mute = Arc::new(FeedbackMute::new());
    let sup_cfg = SupervisorConfig {
        device_id: settings.audio.device_id.clone(),
        fallback_to_default: settings.audio.fallback_to_default,
        vad_sensitivity: settings.audio.vad_sensitivity,
        segmenter: SegmenterConfig {
            preroll_ms: settings.audio.preroll_ms,
            hangover_ms: settings.audio.hangover_ms_command,
            min_speech_ms: 250,
            max_speech_ms: 15_000,
        },
        emit_levels: false,
    };

    let supervisor = AudioSupervisor::spawn(sup_cfg, audio_tx, feedback_mute)?;
    info!(
        "Vocalis --listen-debug đang chạy (chế độ Sleeping: nói 'máy tính ơi' hoặc 'hey computer'; Ctrl+C để thoát)"
    );

    let deadline = exit_after.map(|s| Instant::now() + Duration::from_secs(s));
    let mut last_partial = String::new();

    loop {
        if let Some(dl) = deadline
            && Instant::now() >= dl
        {
            info!("Reached --exit-after timeout, exiting cleanly");
            break;
        }

        match audio_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(AudioEvent::SpeechStart { t: _ }) => {
                last_partial.clear();
                info!("[VAD] SpeechStart");
            }
            Ok(AudioEvent::Frames(frames)) => {
                for rec in &mut recognizers {
                    if let Ok(Some(p)) = rec.accept_frames(&frames)
                        && p != last_partial
                    {
                        info!(lang = rec.lang().as_code(), partial = %p, "[STT] Partial");
                        last_partial = p;
                    }
                }
            }
            Ok(AudioEvent::SpeechEnd { t, utterance }) => {
                let utt_ms = (utterance.len() as u64) * 1000 / 16_000;
                let mut candidates: Vec<CommandFinal> = Vec::with_capacity(recognizers.len());
                for rec in &mut recognizers {
                    match rec.final_result() {
                        Ok(fin) => candidates.push(fin),
                        Err(err) => {
                            error!(lang = rec.lang().as_code(), error = %err, "Vosk final error")
                        }
                    }
                }
                let latency_ms = t.elapsed().as_millis();
                for c in &candidates {
                    info!(
                        lang = c.lang.as_code(),
                        text = %c.text,
                        mean_conf = format!("{:.3}", c.mean_conf),
                        utt_ms,
                        latency_ms,
                        "[STT] Final"
                    );
                }

                let decision = arbitrate(
                    &candidates,
                    settings.general.ui_language,
                    settings.recognition.wake_threshold,
                    |lang, text| {
                        let norm = normalize_text(text);
                        let expected = match lang {
                            Lang::Vi => "máy tính ơi",
                            Lang::En => "hey computer",
                        };
                        (norm == expected).then_some(("wake", None))
                    },
                );
                match decision {
                    ArbitrationDecision::Matched {
                        lang,
                        text,
                        mean_conf,
                        ..
                    } => {
                        info!(
                            lang = lang.as_code(),
                            text = %text,
                            mean_conf = format!("{:.3}", mean_conf),
                            latency_ms,
                            "[WAKE] Detected!"
                        );
                    }
                    ArbitrationDecision::BelowThreshold {
                        lang,
                        text,
                        mean_conf,
                    } => {
                        info!(
                            lang = lang.as_code(),
                            text = %text,
                            mean_conf = format!("{:.3}", mean_conf),
                            "[WAKE] Below threshold"
                        );
                    }
                    ArbitrationDecision::Unknown => {}
                }
            }
            Ok(AudioEvent::SpeechDiscarded) => {
                for rec in &mut recognizers {
                    rec.reset();
                }
            }
            Ok(AudioEvent::Fault(fault)) => {
                warn!(?fault, "[AUDIO] Fault detected");
            }
            Ok(AudioEvent::Recovered { device_name }) => {
                info!(device = %device_name, "[AUDIO] Stream recovered");
            }
            Ok(AudioEvent::Level { .. }) => {}
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    supervisor.stop();
    Ok(())
}
