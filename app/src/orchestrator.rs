use std::collections::BTreeMap;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use core_audio::{
    AudioSupervisor, FeedbackMute, SegmenterConfig, SupervisorConfig, SupervisorControl,
};
use core_common::{
    AudioEvent, AudioFault, BeepKind, Lang, LangChoice, MicStatus, ModeSummary, Settings,
    TargetMode, VocalisPaths,
};
use core_input::{
    Action, BuiltinCmd, ExecOutcome, ExecutorConfig, GridOp, InjectStrategy, MouseButton,
    create_windows_executor,
};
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
use ui_overlay::grid::render::GridRenderData;
use ui_overlay::{
    GridMode, GridModel, MonitorInfo, OverlayPosition, StatusBarState, UiCmd, UiEvent,
    UiOverlayHandle, UiRuntime, enum_monitors, monitor_for_cursor,
};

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
    Partial(String),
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

struct GridSession {
    monitor: MonitorInfo,
    model: GridModel,
}

impl GridSession {
    fn open_on_cursor(settings: &Settings) -> Self {
        let monitors = enum_monitors();
        let monitor = monitor_for_cursor(&monitors);
        let mode = if settings.grid.mode.eq_ignore_ascii_case("dense") {
            GridMode::Dense {
                cols: settings.grid.dense_cols.max(2),
                rows: settings.grid.dense_rows.max(2),
            }
        } else {
            GridMode::Recursive3x3
        };
        let model = GridModel::new(
            monitor.rect,
            mode,
            settings.grid.min_cell_px,
            settings.grid.nudge_step_px,
        );
        Self { monitor, model }
    }

    fn render_data(&self, settings: &Settings) -> GridRenderData {
        GridRenderData::from_model(
            self.monitor,
            &self.model,
            &settings.grid,
            settings.overlay.follow_system_high_contrast,
        )
    }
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

/// Khởi chạy toàn bộ runtime Vocalis (Phase 3: Audio + Vosk + Whisper + Router + InputExecutor + Win32 Overlay/Grid/StatusBar + TTS/Beep + Hot-reload).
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
    let feedback_mute = Arc::new(FeedbackMute::new());
    let mut grid_session: Option<GridSession> = None;

    // 1. Kênh giao tiếp đa luồng (không dùng async runtime — ADR-09).
    let (audio_tx, audio_rx) = bounded::<AudioEvent>(64);
    let (cmd_stt_tx, cmd_stt_rx) = bounded::<CmdSttMsg>(128);
    let (cmd_out_tx, cmd_out_rx) = bounded::<CmdSttOut>(32);
    let (dict_tx, dict_rx) = bounded::<DictMsg>(3);
    let (dict_out_tx, dict_out_rx) = bounded::<DictOut>(8);
    let (exec_tx, exec_rx) = bounded::<ExecMsg>(32);
    let (exec_out_tx, exec_out_rx) = bounded::<Result<ExecOutcome, String>>(32);
    let (ui_ev_tx, ui_ev_rx) = bounded::<UiEvent>(32);
    let (reload_tx, reload_rx) = bounded::<()>(4);

    // 2. Win32 UI thread (Status Bar, Mouse Grid, Beeper, TTS, power/session/display events).
    let initial_status = StatusBarState {
        mode: ModeSummary::Sleeping,
        lang: bundle.settings.general.ui_language,
        position: OverlayPosition::from_str_lossy(&bundle.settings.overlay.position),
        scale: bundle.settings.overlay.scale,
        high_contrast: bundle.settings.overlay.high_contrast,
        follow_system_hc: bundle.settings.overlay.follow_system_high_contrast,
        ..StatusBarState::default()
    };
    let ui_runtime = UiRuntime::spawn(
        initial_status,
        bundle.settings.feedback.beep,
        bundle.settings.feedback.tts,
        bundle.settings.feedback.volume,
        ui_ev_tx,
    )?;
    let ui = ui_runtime.handle();

    // 3. Thread Command STT (Vosk vi + en).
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

    // 4. Thread Dictation STT (Whisper lazy-load).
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

    // 5. Thread Input Executor tuần tự.
    let exec_cfg = build_executor_config(&bundle.settings);
    let exec_thread = thread::Builder::new()
        .name("vocalis-input-exec".to_string())
        .spawn(move || run_exec_loop(exec_cfg, exec_rx, exec_out_tx))
        .context("Failed to spawn input-exec thread")?;

    // 6. AudioSupervisor & Config watcher.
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
                        ui.try_send(UiCmd::SetPartial(String::new()));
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
                            ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                        }
                    }
                    AudioEvent::Fault(fault) => {
                        warn!(?fault, "Audio fault");
                        let status = match &fault {
                            AudioFault::PrivacyBlocked(_) => {
                                ui.try_send(UiCmd::Speak {
                                    text: "Micro đang bị Windows chặn".to_string(),
                                    lang: bundle.settings.general.ui_language,
                                });
                                MicStatus::PrivacyBlocked
                            }
                            other => MicStatus::Reconnecting {
                                reason: format!("{other:?}"),
                            },
                        };
                        ui.try_send(UiCmd::SetMicStatus(status));
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                    }
                    AudioEvent::Recovered { device_name } => {
                        info!(device = %device_name, "Audio recovered");
                        ui.try_send(UiCmd::SetMicStatus(MicStatus::Ok { device_name }));
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Ok));
                    }
                    AudioEvent::Level { .. } => {}
                }
            }

            recv(ui_ev_rx) -> msg => {
                let Ok(ev) = msg else { break };
                match ev {
                    UiEvent::FeedbackMutedForMs(ms) => {
                        feedback_mute.mute_for_ms(ms);
                    }
                    UiEvent::PowerResumed => {
                        info!("System resumed from sleep; restarting audio pipeline");
                        let _ = sup_ctrl.send(SupervisorControl::RestartStream);
                    }
                    UiEvent::SessionLocked(locked) => {
                        info!(locked, "Windows session lock state changed");
                        let _ = sup_ctrl.send(SupervisorControl::SetPaused(locked));
                        if locked {
                            ui.try_send(UiCmd::HideGrid);
                            grid_session = None;
                        }
                    }
                    UiEvent::DisplayChanged => {
                        if let Some(ref mut gs) = grid_session {
                            let monitors = enum_monitors();
                            let mon = monitor_for_cursor(&monitors);
                            gs.monitor = mon;
                            gs.model.switch_monitor(mon.rect);
                            ui.try_send(UiCmd::ShowGrid {
                                data: gs.render_data(&bundle.settings),
                                requested_at: Instant::now(),
                            });
                        }
                    }
                }
            }

            recv(cmd_out_rx) -> msg => {
                let Ok(out) = msg else { break };
                match out {
                    CmdSttOut::Partial(text) => {
                        if sm.mode_summary() != ModeSummary::Sleeping {
                            ui.try_send(UiCmd::SetPartial(text));
                        }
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
                                ui.try_send(UiCmd::SetLastCommand(text));
                                let effects = sm.on_wake(now);
                                apply_effects(
                                    effects,
                                    &mut sm,
                                    &bundle,
                                    &cmd_stt_tx,
                                    &exec_tx,
                                    &sup_ctrl,
                                    &ui,
                                    &mut dictation_post,
                                    &mut grid_session,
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
                                    ui.try_send(UiCmd::SetLastCommand(text));
                                    let effects = sm.on_command(&id, dangerous, action, now);
                                    apply_effects(
                                        effects,
                                        &mut sm,
                                        &bundle,
                                        &cmd_stt_tx,
                                        &exec_tx,
                                        &sup_ctrl,
                                        &ui,
                                        &mut dictation_post,
                                        &mut grid_session,
                                    );
                                }
                                ArbitrationDecision::BelowThreshold { lang, text, mean_conf } => {
                                    info!(lang = lang.as_code(), text = %text, mean_conf, "Command below threshold");
                                    ui.try_send(UiCmd::SetPartial(String::new()));
                                    if mode != ModeSummary::Dictation {
                                        ui.try_send(UiCmd::PlayBeep(BeepKind::Unknown));
                                    }
                                }
                                ArbitrationDecision::Unknown => {
                                    ui.try_send(UiCmd::SetPartial(String::new()));
                                    if mode != ModeSummary::Dictation {
                                        ui.try_send(UiCmd::PlayBeep(BeepKind::Unknown));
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
                                ui.try_send(UiCmd::SetLastCommand(clean.clone()));
                                let _ = exec_tx.send(ExecMsg::Dictation(clean));
                            }
                            DictationOutput::ScratchLast => {
                                info!("Dictation scratch_that");
                                let _ = exec_tx.send(ExecMsg::Action(Action::Builtin {
                                    name: BuiltinCmd::ScratchThat,
                                }));
                            }
                            DictationOutput::Empty => {}
                        }
                    }
                    DictOut::Error(err) => {
                        error!(error = %err, "Dictation error");
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                    }
                }
            }

            recv(exec_out_rx) -> msg => {
                if let Ok(res) = msg {
                    match res {
                        Ok(ExecOutcome::BlockedUipi { target_exe }) => {
                            warn!(?target_exe, "Cửa sổ này đang chạy quyền quản trị, Vocalis không điều khiển được");
                            ui.try_send(UiCmd::Speak {
                                text: "Cửa sổ này đang chạy quyền quản trị, Vocalis không điều khiển được".to_string(),
                                lang: bundle.settings.general.ui_language,
                            });
                        }
                        Ok(ExecOutcome::BlockedSecureDesktop) => {
                            warn!("Windows đang yêu cầu xác nhận bảo mật (Secure Desktop)");
                            ui.try_send(UiCmd::SetLastCommand("Windows đang yêu cầu xác nhận bảo mật".to_string()));
                        }
                        Ok(ExecOutcome::Typed { ime_warning: Some(ime), .. }) => {
                            warn!(ime = %ime, "Phát hiện bộ gõ tiếng Việt đang chạy");
                            ui.try_send(UiCmd::SetLastCommand(format!("Phát hiện {ime} (đang dùng clipboard)")));
                        }
                        Ok(_) => {}
                        Err(err) => {
                            warn!(error = %err, "Input execution error");
                            ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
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
                        ui.try_send(UiCmd::UpdateFeedback {
                            beep: new_bundle.settings.feedback.beep,
                            tts: new_bundle.settings.feedback.tts,
                            volume: new_bundle.settings.feedback.volume,
                        });
                        ui.try_send(UiCmd::UpdateOverlayStyle {
                            position: OverlayPosition::from_str_lossy(&new_bundle.settings.overlay.position),
                            scale: new_bundle.settings.overlay.scale,
                            high_contrast: new_bundle.settings.overlay.high_contrast,
                            follow_system_hc: new_bundle.settings.overlay.follow_system_high_contrast,
                        });
                        let _ = sup_ctrl.send(SupervisorControl::SetSensitivity(
                            new_bundle.settings.audio.vad_sensitivity,
                        ));
                        let _ = exec_tx.send(ExecMsg::UpdateConfig(build_executor_config(
                            &new_bundle.settings,
                        )));
                        bundle = new_bundle;
                        push_mode_grammars(&bundle, sm.mode_summary(), &cmd_stt_tx);
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Ok));
                        info!(commands = bundle.commands.len(), "Config hot-reloaded successfully");
                    }
                    Err(err_msg) => {
                        error!(error = %err_msg, "Hot-reload failed; keeping previous valid config");
                        ui.try_send(UiCmd::SetLastCommand(err_msg));
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                    }
                }
            }

            recv(ticker) -> _ => {
                let now = Instant::now();
                let effects = sm.on_tick(now);
                if !effects.is_empty() {
                    apply_effects(
                        effects,
                        &mut sm,
                        &bundle,
                        &cmd_stt_tx,
                        &exec_tx,
                        &sup_ctrl,
                        &ui,
                        &mut dictation_post,
                        &mut grid_session,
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
    ui_runtime.stop();
    let _ = stt_cmd_thread.join();
    let _ = stt_dict_thread.join();
    let _ = exec_thread.join();
    Ok(())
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

fn current_ui_lang(sm: &ModeStateMachine, settings: &Settings) -> Lang {
    match sm.dictation_lang() {
        LangChoice::En => Lang::En,
        LangChoice::Vi => Lang::Vi,
        LangChoice::Auto => settings.general.ui_language,
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_effects(
    effects: Vec<SmEffect>,
    sm: &mut ModeStateMachine,
    bundle: &ConfigBundle,
    cmd_stt_tx: &Sender<CmdSttMsg>,
    exec_tx: &Sender<ExecMsg>,
    sup_ctrl: &Sender<SupervisorControl>,
    ui: &UiOverlayHandle,
    dictation_post: &mut DictationPostProcessor,
    grid_session: &mut Option<GridSession>,
) {
    for eff in effects {
        match eff {
            SmEffect::Beep(kind) => ui.try_send(UiCmd::PlayBeep(kind)),
            SmEffect::ModeChanged(new_mode) => {
                info!(mode = ?new_mode, "Mode transitioned");
                ui.try_send(UiCmd::SetMode {
                    mode: new_mode,
                    lang: current_ui_lang(sm, &bundle.settings),
                });
                push_mode_grammars(bundle, new_mode, cmd_stt_tx);

                if new_mode == ModeSummary::Grid {
                    let gs = GridSession::open_on_cursor(&bundle.settings);
                    let (cx, cy) = gs.model.target_point();
                    ui.try_send(UiCmd::ShowGrid {
                        data: gs.render_data(&bundle.settings),
                        requested_at: Instant::now(),
                    });
                    let _ = exec_tx.send(ExecMsg::Action(Action::Move {
                        x: cx,
                        y: cy,
                        relative: false,
                    }));
                    *grid_session = Some(gs);
                } else if grid_session.is_some() {
                    ui.try_send(UiCmd::HideGrid);
                    *grid_session = None;
                }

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
                ui.try_send(UiCmd::SetMode {
                    mode: sm.mode_summary(),
                    lang: current_ui_lang(sm, &bundle.settings),
                });
            }
            SmEffect::PromptConfirm { command_id } => {
                let prompt = if bundle.settings.general.ui_language == Lang::Vi {
                    format!("Xác nhận {command_id}? Nói đồng ý trong 5 giây.")
                } else {
                    format!("Confirm {command_id}? Say yes within 5 seconds.")
                };
                info!(command_id = %command_id, "{prompt}");
                ui.try_send(UiCmd::SetLastCommand(prompt.clone()));
                ui.try_send(UiCmd::Speak {
                    text: prompt,
                    lang: bundle.settings.general.ui_language,
                });
            }
            SmEffect::ReleaseKeys => {
                let _ = exec_tx.send(ExecMsg::ReleaseKeys);
            }
            SmEffect::Execute(action) => {
                handle_execute_action(
                    action,
                    sm,
                    bundle,
                    cmd_stt_tx,
                    exec_tx,
                    sup_ctrl,
                    ui,
                    dictation_post,
                    grid_session,
                );
            }
            SmEffect::StatusMessage(msg) => {
                info!(%msg);
                ui.try_send(UiCmd::SetLastCommand(msg));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_execute_action(
    action: Action,
    sm: &mut ModeStateMachine,
    bundle: &ConfigBundle,
    cmd_stt_tx: &Sender<CmdSttMsg>,
    exec_tx: &Sender<ExecMsg>,
    sup_ctrl: &Sender<SupervisorControl>,
    ui: &UiOverlayHandle,
    dictation_post: &mut DictationPostProcessor,
    grid_session: &mut Option<GridSession>,
) {
    match action {
        Action::Grid { op } => {
            if let Some(gs) = grid_session.as_mut() {
                let maybe_pt = match op {
                    GridOp::Select(n) => gs.model.select_cell(n),
                    GridOp::NudgeLeft => Some(gs.model.nudge(-1, 0)),
                    GridOp::NudgeRight => Some(gs.model.nudge(1, 0)),
                    GridOp::NudgeUp => Some(gs.model.nudge(0, -1)),
                    GridOp::NudgeDown => Some(gs.model.nudge(0, 1)),
                    GridOp::Back => gs.model.back(),
                    GridOp::Monitor(idx) => {
                        let monitors = enum_monitors();
                        if let Some(mon) = monitors.into_iter().find(|m| m.index == idx) {
                            gs.monitor = mon;
                            Some(gs.model.switch_monitor(mon.rect))
                        } else {
                            None
                        }
                    }
                };
                if let Some((x, y)) = maybe_pt {
                    ui.try_send(UiCmd::ShowGrid {
                        data: gs.render_data(&bundle.settings),
                        requested_at: Instant::now(),
                    });
                    let _ = exec_tx.send(ExecMsg::Action(Action::Move {
                        x,
                        y,
                        relative: false,
                    }));
                }
            }
        }
        Action::DragMark => {
            if let Some(gs) = grid_session.as_mut() {
                let pt = gs.model.mark_drag();
                info!(?pt, "Marked drag start point on grid");
                ui.try_send(UiCmd::ShowGrid {
                    data: gs.render_data(&bundle.settings),
                    requested_at: Instant::now(),
                });
            }
        }
        Action::DragDrop => {
            if let Some(gs) = grid_session.as_mut()
                && let Some((mx, my)) = gs.model.take_drag_mark()
            {
                let (tx, ty) = gs.model.target_point();
                ui.try_send(UiCmd::HideGrid);
                *grid_session = None;
                let back_eff = sm.on_command(
                    "mode.command",
                    false,
                    Action::Mode {
                        to: TargetMode::Command,
                    },
                    Instant::now(),
                );
                apply_effects(
                    back_eff,
                    sm,
                    bundle,
                    cmd_stt_tx,
                    exec_tx,
                    sup_ctrl,
                    ui,
                    dictation_post,
                    grid_session,
                );
                let drag_seq = Action::Sequence {
                    steps: vec![
                        Action::Move {
                            x: mx,
                            y: my,
                            relative: false,
                        },
                        Action::Delay { ms: 30 },
                        Action::MouseDown {
                            button: MouseButton::Left,
                        },
                        Action::Delay { ms: 60 },
                        Action::Move {
                            x: tx,
                            y: ty,
                            relative: false,
                        },
                        Action::Delay { ms: 60 },
                        Action::MouseUp {
                            button: MouseButton::Left,
                        },
                    ],
                };
                let _ = exec_tx.send(ExecMsg::Action(drag_seq));
            }
        }
        Action::Click { button, count } if grid_session.is_some() => {
            // Ẩn grid TRƯỚC khi gửi click để tránh nhiễu thị giác (mục 4 Phase 3).
            let target_pt = grid_session.as_ref().map(|gs| gs.model.target_point());
            ui.try_send(UiCmd::HideGrid);
            *grid_session = None;
            let back_eff = sm.on_command(
                "mode.command",
                false,
                Action::Mode {
                    to: TargetMode::Command,
                },
                Instant::now(),
            );
            apply_effects(
                back_eff,
                sm,
                bundle,
                cmd_stt_tx,
                exec_tx,
                sup_ctrl,
                ui,
                dictation_post,
                grid_session,
            );
            if let Some((x, y)) = target_pt {
                let seq = Action::Sequence {
                    steps: vec![
                        Action::Move {
                            x,
                            y,
                            relative: false,
                        },
                        Action::Delay { ms: 15 },
                        Action::Click { button, count },
                    ],
                };
                let _ = exec_tx.send(ExecMsg::Action(seq));
            }
        }
        Action::Builtin {
            name: BuiltinCmd::Other(ref name),
        } => match name.as_str() {
            "move_status_bar_top_left" => {
                ui.try_send(UiCmd::MoveStatusBar(OverlayPosition::TopLeft))
            }
            "move_status_bar_top_right" => {
                ui.try_send(UiCmd::MoveStatusBar(OverlayPosition::TopRight))
            }
            "move_status_bar_bottom_left" => {
                ui.try_send(UiCmd::MoveStatusBar(OverlayPosition::BottomLeft))
            }
            "move_status_bar_bottom_right" => {
                ui.try_send(UiCmd::MoveStatusBar(OverlayPosition::BottomRight))
            }
            _ => {}
        },
        Action::Builtin {
            name: BuiltinCmd::ReadStatus,
        } => {
            let text = format!(
                "Chế độ {:?}, ngôn ngữ {:?}",
                sm.mode_summary(),
                sm.dictation_lang()
            );
            ui.try_send(UiCmd::SetLastCommand(text.clone()));
            ui.try_send(UiCmd::Speak {
                text,
                lang: bundle.settings.general.ui_language,
            });
        }
        other => {
            let _ = exec_tx.send(ExecMsg::Action(other));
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
                        let _ = tx.try_send(CmdSttOut::Partial(p));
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
