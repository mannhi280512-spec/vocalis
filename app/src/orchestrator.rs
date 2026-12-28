use std::collections::BTreeMap;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use core_audio::{
    AudioSupervisor, FeedbackMute, SegmenterConfig, SupervisorConfig, SupervisorControl,
};
use core_common::{AudioEvent, BeepKind, Lang, LangChoice, ModeSummary, Settings, VocalisPaths};
use core_input::{Action, ExecOutcome, ExecutorConfig, InjectStrategy, create_windows_executor};
use core_nlu::{
    CommandMatcher, DictationOutput, DictationPostProcessor, generate_grammar_for_mode,
    normalize_text,
};
use core_stt::{
    ArbitrationDecision, CommandFinal, CommandRecognizer, DictationEngine, ModelsManifest,
    VoskCommandRecognizer, WhisperConfig, WhisperDictationEngine, arbitrate,
};
use crossbeam_channel::{Receiver, Sender, bounded, select, tick};
use tracing::{error, info, warn};
use ui_overlay::Beeper;

use crate::config_mgr::{
    ConfigBundle, load_initial_or_recover, start_config_watcher, try_load_bundle,
};
use crate::state_machine::{ModeStateMachine, SmEffect};

enum CmdSttMsg {
    Frames(Arc<[i16]>),
    Finalize(Instant),
    Reset,
    UpdateGrammars { vi: Vec<String>, en: Vec<String> },
    Shutdown,
}

enum CmdSttOut {
    Partial {
        lang: Lang,
        text: String,
    },
    Final {
        t_end: Instant,
        candidates: Vec<CommandFinal>,
    },
}

enum DictMsg {
    Utterance { pcm: Arc<[i16]>, lang: LangChoice },
    CheckIdle,
    Shutdown,
}

enum DictOut {
    Result { text: String },
    Error(String),
}

enum ExecMsg {
    Action(Action),
    Dictation(String),
    ReleaseKeys,
    UpdateConfig(ExecutorConfig),
    Shutdown,
}

fn build_executor_config(settings: &Settings) -> ExecutorConfig {
    let mut per_app = BTreeMap::new();
    for (k, v) in &settings.dictation.per_app {
        per_app.insert(k.clone(), InjectStrategy::from_str_lossy(v));
    }
    ExecutorConfig {
        inject_strategy: InjectStrategy::from_str_lossy(&settings.dictation.inject_strategy),
        clipboard_restore_delay_ms: settings.dictation.clipboard_restore_delay_ms,
        per_app,
    }
}

/// Khởi chạy toàn bộ runtime điều khiển giọng nói Phase 2 (AudioSupervisor + Vosk + Whisper + Router + InputExecutor + Beep + Hot-reload).
pub fn run_engine(paths: &VocalisPaths, exit_after: Option<u64>) -> Result<()> {
    let mut bundle: ConfigBundle = load_initial_or_recover(paths);
    for issue in &bundle.issues {
        warn!(?issue, "Command validation warning");
    }

    let mut matcher = CommandMatcher::new(
        bundle.commands.clone(),
        bundle.settings.recognition.fuzzy_threshold,
    );
    let mut sm = ModeStateMachine::new(
        bundle.settings.dictation.language,
        bundle.settings.general.command_idle_timeout_sec,
        bundle.settings.recognition.confirm_all_commands,
        Instant::now(),
    );
    let mut dictation_post = DictationPostProcessor::new(bundle.settings.dictation.auto_capitalize);
    let mut beeper = Beeper::new(
        bundle.settings.feedback.beep,
        bundle.settings.feedback.volume,
    );
    let feedback_mute = Arc::new(FeedbackMute::new());

    // 1. Khởi tạo các kênh giao tiếp giữa các thread (không dùng async runtime — ADR-09).
    let (audio_tx, audio_rx) = bounded::<AudioEvent>(64);
    let (cmd_stt_tx, cmd_stt_rx) = bounded::<CmdSttMsg>(128);
    let (cmd_out_tx, cmd_out_rx) = bounded::<CmdSttOut>(32);
    // Hàng đợi Dictation giới hạn 3 utterance để tránh trễ tích lũy (mục 3.3).
    let (dict_tx, dict_rx) = bounded::<DictMsg>(3);
    let (dict_out_tx, dict_out_rx) = bounded::<DictOut>(8);
    let (exec_tx, exec_rx) = bounded::<ExecMsg>(32);
    let (exec_out_tx, exec_out_rx) = bounded::<Result<ExecOutcome, String>>(32);
    let (reload_tx, reload_rx) = bounded::<()>(4);

    // 2. Thread Command STT (Vosk vi + en).
    let init_vi_grm = generate_grammar_for_mode(
        &bundle.commands,
        &bundle.settings.general.wake_words,
        Lang::Vi,
        ModeSummary::Sleeping,
    );
    let init_en_grm = generate_grammar_for_mode(
        &bundle.commands,
        &bundle.settings.general.wake_words,
        Lang::En,
        ModeSummary::Sleeping,
    );

    let mut cmd_recs: Vec<VoskCommandRecognizer> = Vec::new();
    for &lang in &bundle.settings.recognition.command_languages {
        let model_dir = ModelsManifest::resolve_vosk_path(paths, lang).with_context(|| {
            format!("Thiếu model Vosk cho {lang:?}. Chạy scripts/fetch-deps.ps1 trước.")
        })?;
        let grm = match lang {
            Lang::Vi => &init_vi_grm,
            Lang::En => &init_en_grm,
        };
        let (rec, oov) = VoskCommandRecognizer::load(lang, &model_dir, grm)?;
        if !oov.is_empty() {
            warn!(?lang, ?oov, "Wake grammar contains OOV words");
        }
        info!(?lang, model = %model_dir.display(), "Loaded Vosk recognizer");
        cmd_recs.push(rec);
    }

    let stt_cmd_thread = thread::Builder::new()
        .name("vocalis-stt-cmd".to_string())
        .spawn(move || run_cmd_stt_loop(cmd_recs, cmd_stt_rx, cmd_out_tx))
        .context("Failed to spawn stt-cmd thread")?;

    // 3. Thread Dictation STT (Whisper lazy-load, auto idle-unload).
    let whisper_path =
        ModelsManifest::resolve_whisper_path(paths, &bundle.settings.dictation.whisper_model)
            .unwrap_or_else(|| {
                paths
                    .whisper_models_dir()
                    .join(ModelsManifest::whisper_filename(
                        &bundle.settings.dictation.whisper_model,
                    ))
            });
    let whisper_cfg = WhisperConfig {
        model_path: whisper_path,
        threads: bundle.settings.dictation.whisper_threads,
        initial_prompt: bundle.settings.dictation.initial_prompt.clone(),
        idle_unload_minutes: bundle.settings.dictation.whisper_idle_unload_minutes,
        hallucination: bundle.hallucinations.clone(),
    };
    let stt_dict_thread = thread::Builder::new()
        .name("vocalis-stt-dict".to_string())
        .spawn(move || run_dictation_loop(whisper_cfg, dict_rx, dict_out_tx))
        .context("Failed to spawn stt-dict thread")?;

    // 4. Thread Input Executor tuần tự.
    let exec_cfg = build_executor_config(&bundle.settings);
    let exec_thread = thread::Builder::new()
        .name("vocalis-input-exec".to_string())
        .spawn(move || run_exec_loop(exec_cfg, exec_rx, exec_out_tx))
        .context("Failed to spawn input-exec thread")?;

    // 5. AudioSupervisor & Config watcher (300 ms debounce).
    let sup_cfg = SupervisorConfig {
        device_id: bundle.settings.audio.device_id.clone(),
        fallback_to_default: bundle.settings.audio.fallback_to_default,
        vad_sensitivity: bundle.settings.audio.vad_sensitivity,
        segmenter: SegmenterConfig {
            preroll_ms: bundle.settings.audio.preroll_ms,
            hangover_ms: bundle.settings.audio.hangover_ms_command,
            min_speech_ms: 250,
            max_speech_ms: 15_000,
        },
        emit_levels: false,
    };
    let supervisor = AudioSupervisor::spawn(sup_cfg, audio_tx, Arc::clone(&feedback_mute))?;
    let sup_ctrl = supervisor.control_sender();
    let _watcher = start_config_watcher(&paths.config_dir, reload_tx);

    info!(
        mode = ?sm.mode_summary(),
        "Vocalis engine ready (nói 'máy tính ơi' hoặc 'hey computer' để bắt đầu; Ctrl+C để thoát)"
    );

    let ticker = tick(Duration::from_millis(250));
    let deadline = exit_after.map(|s| Instant::now() + Duration::from_secs(s));
    let mut last_whisper_idle_check = Instant::now();

    loop {
        if let Some(dl) = deadline
            && Instant::now() >= dl
        {
            info!("Reached --exit-after timeout, shutting down engine cleanly");
            break;
        }

        select! {
            recv(audio_rx) -> msg => {
                let Ok(ev) = msg else { break };
                match ev {
                    AudioEvent::SpeechStart { .. } => {}
                    AudioEvent::Frames(frames) => {
                        let _ = cmd_stt_tx.try_send(CmdSttMsg::Frames(frames));
                    }
                    AudioEvent::SpeechDiscarded => {
                        let _ = cmd_stt_tx.try_send(CmdSttMsg::Reset);
                    }
                    AudioEvent::SpeechEnd { t, utterance } => {
                        let _ = cmd_stt_tx.send(CmdSttMsg::Finalize(t));
                        if sm.mode_summary() == ModeSummary::Dictation
                            && dict_tx
                                .try_send(DictMsg::Utterance {
                                    pcm: utterance,
                                    lang: sm.dictation_lang(),
                                })
                                .is_err()
                        {
                            warn!("Dictation queue full (3); please speak more slowly");
                            play_beep(&beeper, &feedback_mute, BeepKind::Error);
                        }
                    }
                    AudioEvent::Fault(fault) => {
                        warn!(?fault, "Audio fault");
                        play_beep(&beeper, &feedback_mute, BeepKind::Error);
                    }
                    AudioEvent::Recovered { device_name } => {
                        info!(device = %device_name, "Audio recovered");
                        play_beep(&beeper, &feedback_mute, BeepKind::Ok);
                    }
                    AudioEvent::Level { .. } => {}
                }
            }

            recv(cmd_out_rx) -> msg => {
                let Ok(out) = msg else { break };
                match out {
                    CmdSttOut::Partial { lang, text } => {
                        tracing::debug!(lang = lang.as_code(), partial = %text, "Partial");
                    }
                    CmdSttOut::Final { t_end, candidates } => {
                        let now = Instant::now();
                        let mode = sm.mode_summary();
                        let latency_ms = t_end.elapsed().as_millis();

                        if mode == ModeSummary::Sleeping {
                            let decision = arbitrate(
                                &candidates,
                                bundle.settings.general.ui_language,
                                bundle.settings.recognition.wake_threshold,
                                |_lang, text| {
                                    let norm = normalize_text(text);
                                    bundle
                                        .settings
                                        .general
                                        .wake_words
                                        .iter()
                                        .any(|w| normalize_text(w) == norm)
                                        .then_some(("wake", None))
                                },
                            );
                            if let ArbitrationDecision::Matched { lang, text, mean_conf, .. } = decision {
                                info!(lang = lang.as_code(), text = %text, mean_conf, latency_ms, "Wake word recognized");
                                let effects = sm.on_wake(now);
                                apply_effects(
                                    effects,
                                    &bundle,
                                    &cmd_stt_tx,
                                    &exec_tx,
                                    &sup_ctrl,
                                    &beeper,
                                    &feedback_mute,
                                    &mut dictation_post,
                                );
                            }
                        } else {
                            let decision = arbitrate(
                                &candidates,
                                bundle.settings.general.ui_language,
                                bundle.settings.recognition.command_threshold,
                                |lang, text| {
                                    let m = matcher.match_text(lang, mode, text)?;
                                    let id = m.command.id.clone();
                                    let dangerous = m.command.dangerous;
                                    let min_conf = m.command.min_confidence;
                                    let action = Action::from_spec(&m.command.action, &m.slots).ok()?;
                                    Some(((id, dangerous, action), min_conf))
                                },
                            );
                            match decision {
                                ArbitrationDecision::Matched {
                                    lang,
                                    text,
                                    mean_conf,
                                    matched: (id, dangerous, action),
                                } => {
                                    info!(lang = lang.as_code(), id = %id, text = %text, mean_conf, latency_ms, "Command matched");
                                    let effects = sm.on_command(&id, dangerous, action, now);
                                    apply_effects(
                                        effects,
                                        &bundle,
                                        &cmd_stt_tx,
                                        &exec_tx,
                                        &sup_ctrl,
                                        &beeper,
                                        &feedback_mute,
                                        &mut dictation_post,
                                    );
                                }
                                ArbitrationDecision::BelowThreshold { lang, text, mean_conf } => {
                                    info!(lang = lang.as_code(), text = %text, mean_conf, "Command below threshold");
                                    if mode != ModeSummary::Dictation {
                                        play_beep(&beeper, &feedback_mute, BeepKind::Unknown);
                                    }
                                }
                                ArbitrationDecision::Unknown => {
                                    if mode != ModeSummary::Dictation {
                                        play_beep(&beeper, &feedback_mute, BeepKind::Unknown);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            recv(dict_out_rx) -> msg => {
                let Ok(out) = msg else { break };
                match out {
                    DictOut::Result { text } => {
                        if sm.mode_summary() != ModeSummary::Dictation {
                            continue;
                        }
                        match dictation_post.process(&text, sm.dictation_lang()) {
                            DictationOutput::Text(clean) => {
                                info!(text = %clean, "Dictation typing");
                                let _ = exec_tx.send(ExecMsg::Dictation(clean));
                            }
                            DictationOutput::ScratchLast => {
                                info!("Dictation scratch_that");
                                let _ = exec_tx.send(ExecMsg::Action(Action::Builtin {
                                    name: core_input::BuiltinCmd::ScratchThat,
                                }));
                            }
                            DictationOutput::Empty => {}
                        }
                    }
                    DictOut::Error(err) => {
                        error!(error = %err, "Dictation error");
                        play_beep(&beeper, &feedback_mute, BeepKind::Error);
                    }
                }
            }

            recv(exec_out_rx) -> msg => {
                if let Ok(res) = msg {
                    match res {
                        Ok(ExecOutcome::BlockedUipi { target_exe }) => {
                            warn!(?target_exe, "Cửa sổ này đang chạy quyền quản trị, Vocalis không điều khiển được");
                            play_beep(&beeper, &feedback_mute, BeepKind::Error);
                        }
                        Ok(ExecOutcome::BlockedSecureDesktop) => {
                            warn!("Windows đang ở Secure Desktop, tạm dừng đầu vào");
                        }
                        Ok(ExecOutcome::Typed { ime_warning: Some(ime), .. }) => {
                            warn!(ime = %ime, "Phát hiện bộ gõ tiếng Việt đang chạy; khuyên chuyển sang chế độ E hoặc dùng clipboard fallback");
                        }
                        Ok(_) => {}
                        Err(err) => {
                            warn!(error = %err, "Input execution error");
                            play_beep(&beeper, &feedback_mute, BeepKind::Error);
                        }
                    }
                }
            }

            recv(reload_rx) -> _ => {
                info!("Detected config change; hot-reloading TOML");
                match try_load_bundle(paths) {
                    Ok(new_bundle) => {
                        for issue in &new_bundle.issues {
                            warn!(?issue, "Hot-reload command validation warning");
                        }
                        matcher = CommandMatcher::new(
                            new_bundle.commands.clone(),
                            new_bundle.settings.recognition.fuzzy_threshold,
                        );
                        sm.update_policy(
                            new_bundle.settings.dictation.language,
                            new_bundle.settings.general.command_idle_timeout_sec,
                            new_bundle.settings.recognition.confirm_all_commands,
                        );
                        beeper.update(
                            new_bundle.settings.feedback.beep,
                            new_bundle.settings.feedback.volume,
                        );
                        let _ = sup_ctrl.send(SupervisorControl::SetSensitivity(
                            new_bundle.settings.audio.vad_sensitivity,
                        ));
                        let _ = exec_tx.send(ExecMsg::UpdateConfig(build_executor_config(
                            &new_bundle.settings,
                        )));
                        bundle = new_bundle;
                        push_mode_grammars(&bundle, sm.mode_summary(), &cmd_stt_tx);
                        play_beep(&beeper, &feedback_mute, BeepKind::Ok);
                        info!(commands = bundle.commands.len(), "Config hot-reloaded successfully");
                    }
                    Err(err_msg) => {
                        error!(error = %err_msg, "Hot-reload failed; keeping previous valid config");
                        play_beep(&beeper, &feedback_mute, BeepKind::Error);
                    }
                }
            }

            recv(ticker) -> _ => {
                let now = Instant::now();
                let effects = sm.on_tick(now);
                if !effects.is_empty() {
                    apply_effects(
                        effects,
                        &bundle,
                        &cmd_stt_tx,
                        &exec_tx,
                        &sup_ctrl,
                        &beeper,
                        &feedback_mute,
                        &mut dictation_post,
                    );
                }
                if last_whisper_idle_check.elapsed() >= Duration::from_secs(30) {
                    let _ = dict_tx.try_send(DictMsg::CheckIdle);
                    last_whisper_idle_check = now;
                }
            }
        }
    }

    // Dừng sạch mọi thread.
    supervisor.stop();
    let _ = cmd_stt_tx.send(CmdSttMsg::Shutdown);
    let _ = dict_tx.send(DictMsg::Shutdown);
    let _ = exec_tx.send(ExecMsg::Shutdown);
    let _ = stt_cmd_thread.join();
    let _ = stt_dict_thread.join();
    let _ = exec_thread.join();
    Ok(())
}

fn play_beep(beeper: &Beeper, mute: &FeedbackMute, kind: BeepKind) {
    let dur = beeper.play(kind);
    mute.mute_for_ms(dur);
}

fn push_mode_grammars(bundle: &ConfigBundle, mode: ModeSummary, cmd_stt_tx: &Sender<CmdSttMsg>) {
    let vi = generate_grammar_for_mode(
        &bundle.commands,
        &bundle.settings.general.wake_words,
        Lang::Vi,
        mode,
    );
    let en = generate_grammar_for_mode(
        &bundle.commands,
        &bundle.settings.general.wake_words,
        Lang::En,
        mode,
    );
    let _ = cmd_stt_tx.send(CmdSttMsg::UpdateGrammars { vi, en });
}

#[allow(clippy::too_many_arguments)]
fn apply_effects(
    effects: Vec<SmEffect>,
    bundle: &ConfigBundle,
    cmd_stt_tx: &Sender<CmdSttMsg>,
    exec_tx: &Sender<ExecMsg>,
    sup_ctrl: &Sender<SupervisorControl>,
    beeper: &Beeper,
    mute: &FeedbackMute,
    dictation_post: &mut DictationPostProcessor,
) {
    for eff in effects {
        match eff {
            SmEffect::Beep(kind) => play_beep(beeper, mute, kind),
            SmEffect::ModeChanged(new_mode) => {
                info!(mode = ?new_mode, "Mode transitioned");
                push_mode_grammars(bundle, new_mode, cmd_stt_tx);
                let hangover_ms = if new_mode == ModeSummary::Dictation {
                    dictation_post.reset();
                    bundle.settings.audio.hangover_ms_dictation
                } else {
                    bundle.settings.audio.hangover_ms_command
                };
                let min_speech_ms = if new_mode == ModeSummary::Dictation {
                    400
                } else {
                    250
                };
                let _ = sup_ctrl.send(SupervisorControl::SetSegmenter(SegmenterConfig {
                    preroll_ms: bundle.settings.audio.preroll_ms,
                    hangover_ms,
                    min_speech_ms,
                    max_speech_ms: 15_000,
                }));
            }
            SmEffect::DictationLangChanged(lang) => {
                info!(?lang, "Dictation language updated");
            }
            SmEffect::PromptConfirm { command_id } => {
                info!(command_id = %command_id, "Xác nhận lệnh nguy hiểm: nói 'đồng ý' / 'yes' trong 5 giây");
            }
            SmEffect::ReleaseKeys => {
                let _ = exec_tx.send(ExecMsg::ReleaseKeys);
            }
            SmEffect::Execute(action) => {
                let _ = exec_tx.send(ExecMsg::Action(action));
            }
            SmEffect::StatusMessage(msg) => {
                info!(%msg);
            }
        }
    }
}

fn run_cmd_stt_loop(
    mut recs: Vec<VoskCommandRecognizer>,
    rx: Receiver<CmdSttMsg>,
    tx: Sender<CmdSttOut>,
) {
    let mut last_partial = String::new();
    while let Ok(msg) = rx.recv() {
        match msg {
            CmdSttMsg::Frames(frames) => {
                for rec in &mut recs {
                    if let Ok(Some(p)) = rec.accept_frames(&frames)
                        && p != last_partial
                    {
                        last_partial = p.clone();
                        let _ = tx.try_send(CmdSttOut::Partial {
                            lang: rec.lang(),
                            text: p,
                        });
                    }
                }
            }
            CmdSttMsg::Finalize(t_end) => {
                last_partial.clear();
                let mut candidates = Vec::with_capacity(recs.len());
                for rec in &mut recs {
                    if let Ok(fin) = rec.final_result() {
                        candidates.push(fin);
                    }
                }
                let _ = tx.send(CmdSttOut::Final { t_end, candidates });
            }
            CmdSttMsg::Reset => {
                last_partial.clear();
                for rec in &mut recs {
                    rec.reset();
                }
            }
            CmdSttMsg::UpdateGrammars { vi, en } => {
                last_partial.clear();
                for rec in &mut recs {
                    let grm = match rec.lang() {
                        Lang::Vi => &vi,
                        Lang::En => &en,
                    };
                    match rec.set_grammar(grm) {
                        Ok(oov) if !oov.is_empty() => {
                            warn!(
                                lang = rec.lang().as_code(),
                                ?oov,
                                "OOV words in updated grammar"
                            );
                        }
                        Err(err) => {
                            error!(lang = rec.lang().as_code(), error = %err, "Failed to update Vosk grammar");
                        }
                        _ => {}
                    }
                }
            }
            CmdSttMsg::Shutdown => break,
        }
    }
}

fn run_dictation_loop(cfg: WhisperConfig, rx: Receiver<DictMsg>, tx: Sender<DictOut>) {
    let mut engine = WhisperDictationEngine::new(cfg);
    while let Ok(msg) = rx.recv() {
        match msg {
            DictMsg::Utterance { pcm, lang } => match engine.transcribe(&pcm, lang) {
                Ok(res) if !res.filtered_out && !res.text.is_empty() => {
                    let _ = tx.send(DictOut::Result { text: res.text });
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = tx.send(DictOut::Error(err.to_string()));
                }
            },
            DictMsg::CheckIdle => {
                engine.maybe_unload_idle();
            }
            DictMsg::Shutdown => {
                engine.unload();
                break;
            }
        }
    }
}

fn run_exec_loop(
    cfg: ExecutorConfig,
    rx: Receiver<ExecMsg>,
    tx: Sender<Result<ExecOutcome, String>>,
) {
    let mut exec = create_windows_executor(cfg);
    while let Ok(msg) = rx.recv() {
        match msg {
            ExecMsg::Action(action) => {
                let res = exec.execute(&action).map_err(|e| e.to_string());
                let _ = tx.send(res);
            }
            ExecMsg::Dictation(text) => {
                let res = exec.inject_dictation(&text).map_err(|e| e.to_string());
                let _ = tx.send(res);
            }
            ExecMsg::ReleaseKeys => {
                let _ = exec.release_all_modifiers();
            }
            ExecMsg::UpdateConfig(new_cfg) => {
                exec.update_config(new_cfg);
            }
            ExecMsg::Shutdown => {
                let _ = exec.release_all_modifiers();
                break;
            }
        }
    }
}
