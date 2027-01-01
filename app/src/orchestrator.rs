use std::collections::{BTreeMap, HashMap, VecDeque};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use core_audio::{
    AudioSupervisor, CpalDeviceEnumerator, DeviceEnumerator, FeedbackMute, SegmenterConfig,
    SupervisorConfig, SupervisorControl,
};
use core_common::{
    AudioEvent, AudioFault, BeepKind, BenchmarkDto, DeviceDto, EngineStatusDto, IpcCommand,
    IpcEvent, IpcResponse, Lang, LangChoice, MicStatus, ModeSummary, ReloadConfigDto, Settings,
    SettingsNavAction, TargetMode, TestCommandDto, VocalisPaths,
};
use core_input::{
    Action, BuiltinCmd, ExecOutcome, ExecutorConfig, GridOp, InjectStrategy, MouseButton,
    ScrollDir, create_windows_executor,
};
use core_nlu::{
    CommandMatcher, DictationOutput, DictationPostProcessor, generate_grammar_for_mode,
    normalize_text,
};
use core_stt::{
    ArbitrationDecision, CommandFinal, CommandRecognizer, DictationEngine, ModelsManifest,
    VoskCommandRecognizer, WhisperConfig, WhisperDictationEngine, arbitrate, benchmark_whisper,
};
use crossbeam_channel::{Receiver, Sender, after, bounded, never, select, tick};
use tracing::{error, info, warn};
use ui_overlay::grid::render::GridRenderData;
use ui_overlay::{
    AgentEffectStyle, AgentImpactEvent, AgentPlanPreview, AgentStepKind, AgentWaypoint, GridMode,
    GridModel, MonitorInfo, OverlayPosition, OverlayTheme, StatusBarState, TrayAction, UiCmd,
    UiEvent, UiOverlayHandle, UiRuntime, UiSpawnOptions, current_cursor_pos, enum_monitors,
    monitor_for_cursor, sample_smooth_path,
};

use crate::autostart;
use crate::config_mgr::{
    ConfigBundle, load_initial_or_recover, start_config_watcher, try_load_bundle,
};
use crate::ipc_server::{IpcBroadcaster, IpcEnvelope, start_ipc_server};
use crate::power;
use crate::state_machine::{ModeStateMachine, SmEffect};

enum CmdSttMsg {
    Frames(Arc<[i16]>),
    Finalize(Instant),
    Reset,
    UpdateGrammars {
        vi: Vec<String>,
        en: Vec<String>,
    },
    SetFreeForm(Lang),
    CheckOov {
        lang: Lang,
        phrase: String,
        reply: Sender<Vec<String>>,
    },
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
    Utterance {
        pcm: Arc<[i16]>,
        lang: LangChoice,
        for_command_fallback: bool,
    },
    UpdateConfig(WhisperConfig),
    CheckIdle,
    Shutdown,
}

enum DictOut {
    Result {
        text: String,
        for_command_fallback: bool,
    },
    Error(String),
}

enum ExecMsg {
    Action(Action),
    Dictation(String),
    ReleaseKeys,
    UpdateConfig(ExecutorConfig),
    Shutdown,
}

/// Tác vụ thực thi có hẹn giờ ngắn sau pha gợi ý trước đường đi của Agent (non-blocking, hủy tức thì được).
struct PendingAgentExec {
    run_at: Instant,
    action: Option<Action>,
    impact: Option<AgentImpactEvent>,
}

fn build_agent_fx_style(settings: &Settings) -> AgentEffectStyle {
    AgentEffectStyle {
        enabled: settings.overlay.agent_effects_enabled,
        screen_aura: settings.overlay.agent_screen_aura,
        path_preview: settings.overlay.agent_path_preview,
        action_badge: settings.overlay.agent_action_badge,
        theme: OverlayTheme::from_str_lossy(&settings.overlay.theme),
        high_contrast: settings.overlay.high_contrast,
        follow_system_hc: settings.overlay.follow_system_high_contrast,
        scale: settings.overlay.scale,
    }
}

struct LearnSession {
    command_id: String,
    lang: Lang,
    reps: u8,
    samples: Vec<String>,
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

fn build_whisper_config(paths: &VocalisPaths, bundle: &ConfigBundle) -> WhisperConfig {
    let whisper_path =
        ModelsManifest::resolve_whisper_path(paths, &bundle.settings.dictation.whisper_model)
            .unwrap_or_else(|| {
                paths
                    .whisper_models_dir()
                    .join(ModelsManifest::whisper_filename(
                        &bundle.settings.dictation.whisper_model,
                    ))
            });
    WhisperConfig {
        model_path: whisper_path,
        threads: bundle.settings.dictation.whisper_threads,
        initial_prompt: bundle.settings.dictation.initial_prompt.clone(),
        idle_unload_minutes: bundle.settings.dictation.whisper_idle_unload_minutes,
        hallucination: bundle.hallucinations.clone(),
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

/// Khởi chạy toàn bộ pipeline đa luồng Vocalis (Audio -> Vosk/Whisper -> Router -> Win32 UI + Tray + IPC -> Input).
pub fn run_engine(paths: &VocalisPaths, exit_after: Option<u64>, user_sid: &str) -> Result<()> {
    let mut bundle = load_initial_or_recover(paths);
    for issue in &bundle.issues {
        warn!(?issue, "Command validation warning");
    }

    let mut matcher = CommandMatcher::new(
        bundle.commands.clone(),
        bundle.settings.recognition.fuzzy_threshold,
    );
    let mut dictation_post = DictationPostProcessor::new(bundle.settings.dictation.auto_capitalize);
    let mut sm = ModeStateMachine::new(
        bundle.settings.dictation.language,
        bundle.settings.general.command_idle_timeout_sec,
        bundle.settings.recognition.confirm_all_commands,
        Instant::now(),
    );
    let mut grid_session: Option<GridSession> = None;
    let mut learn_session: Option<LearnSession> = None;
    let mut pending_execs: VecDeque<PendingAgentExec> = VecDeque::new();
    let mut current_mic_status = MicStatus::Ok {
        device_name: bundle.settings.audio.device_id.clone(),
    };
    let whisper_loaded = Arc::new(AtomicBool::new(false));
    let feedback_mute = Arc::new(FeedbackMute::new());

    // 1. Các channel giao tiếp giữa các thread (bounded, không dùng async runtime — ADR-09).
    let (audio_tx, audio_rx) = bounded::<AudioEvent>(64);
    let (cmd_stt_tx, cmd_stt_rx) = bounded::<CmdSttMsg>(64);
    let (cmd_out_tx, cmd_out_rx) = bounded::<CmdSttOut>(32);
    let (dict_tx, dict_rx) = bounded::<DictMsg>(3);
    let (dict_out_tx, dict_out_rx) = bounded::<DictOut>(8);
    let (exec_tx, exec_rx) = bounded::<ExecMsg>(32);
    let (exec_out_tx, exec_out_rx) = bounded::<Result<ExecOutcome, String>>(32);
    let (ui_ev_tx, ui_ev_rx) = bounded::<UiEvent>(32);
    let (reload_tx, reload_rx) = bounded::<()>(4);
    let (ipc_req_tx, ipc_req_rx) = bounded::<IpcEnvelope>(32);

    // 2. IPC Named Pipe server (`\\.\pipe\vocalis-<user-sid>`).
    let (ipc_broadcaster, ipc_shutdown) =
        start_ipc_server(user_sid, ipc_req_tx).map_err(|e| anyhow::anyhow!(e))?;

    // 3. Win32 UI thread (Status Bar, Mouse Grid, System Tray, Caretaker Hotkey, Beeper, TTS).
    let initial_status = StatusBarState {
        mode: ModeSummary::Sleeping,
        lang: bundle.settings.general.ui_language,
        position: OverlayPosition::from_str_lossy(&bundle.settings.overlay.position),
        scale: bundle.settings.overlay.scale,
        theme: OverlayTheme::from_str_lossy(&bundle.settings.overlay.theme),
        high_contrast: bundle.settings.overlay.high_contrast,
        follow_system_hc: bundle.settings.overlay.follow_system_high_contrast,
        ..StatusBarState::default()
    };
    let ui_runtime = UiRuntime::spawn(
        UiSpawnOptions {
            initial_status,
            agent_fx_style: build_agent_fx_style(&bundle.settings),
            beep_enabled: bundle.settings.feedback.beep,
            tts_enabled: bundle.settings.feedback.tts,
            feedback_volume: bundle.settings.feedback.volume,
            enable_tray: true,
            caretaker_hotkey: bundle.settings.general.caretaker_pause_hotkey.clone(),
        },
        ui_ev_tx,
    )?;
    let ui = ui_runtime.handle();

    // 4. Thread Command STT (Vosk vi + en).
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

    let ui_cmd_wd = ui.clone();
    let ui_lang_init = bundle.settings.general.ui_language;
    let stt_cmd_thread = thread::Builder::new()
        .name("vocalis-stt-cmd".to_string())
        .spawn(move || run_cmd_stt_loop(cmd_recs, cmd_stt_rx, cmd_out_tx, ui_cmd_wd, ui_lang_init))
        .context("Failed to spawn stt-cmd thread")?;

    // 5. Thread Dictation STT (Whisper / PhoWhisper lazy-load + hot-reload + watchdog).
    let whisper_cfg = build_whisper_config(paths, &bundle);
    let whisper_loaded_bg = Arc::clone(&whisper_loaded);
    let ui_dict_wd = ui.clone();
    let stt_dict_thread = thread::Builder::new()
        .name("vocalis-stt-dict".to_string())
        .spawn(move || {
            run_dictation_watchdog(
                whisper_cfg,
                dict_rx,
                dict_out_tx,
                whisper_loaded_bg,
                ui_dict_wd,
                ui_lang_init,
            )
        })
        .context("Failed to spawn stt-dict thread")?;

    // 6. Thread Input Executor tuần tự (+ watchdog khởi động lại khi panic).
    let exec_cfg = build_executor_config(&bundle.settings);
    let ui_exec_wd = ui.clone();
    let exec_thread = thread::Builder::new()
        .name("vocalis-input-exec".to_string())
        .spawn(move || run_exec_watchdog(exec_cfg, exec_rx, exec_out_tx, ui_exec_wd, ui_lang_init))
        .context("Failed to spawn input-exec thread")?;

    // 7. AudioSupervisor & Config watcher.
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
    let mut sleeping_since: Option<Instant> = Some(Instant::now());
    let mut eco_qos_active = false;
    let mut last_cmd_utterance: Option<Arc<[i16]>> = None;
    let mut last_ui_rms_emit = Instant::now();

    loop {
        if let Some(dl) = deadline
            && Instant::now() >= dl
        {
            info!("Reached --exit-after timeout, shutting down engine cleanly");
            break;
        }

        let next_pending_rx = if let Some(front) = pending_execs.front() {
            after(front.run_at.saturating_duration_since(Instant::now()))
        } else {
            never()
        };

        select! {
            recv(next_pending_rx) -> _ => {
                let now = Instant::now();
                while let Some(front) = pending_execs.front() {
                    if front.run_at > now {
                        break;
                    }
                    let Some(item) = pending_execs.pop_front() else {
                        break;
                    };
                    if let Some(impact) = item.impact {
                        ui.try_send(UiCmd::TriggerAgentImpact(impact));
                    }
                    if let Some(act) = item.action {
                        let _ = exec_tx.send(ExecMsg::Action(act));
                    }
                }
            }

            recv(audio_rx) -> msg => {
                let Ok(ev) = msg else { break };
                match ev {
                    AudioEvent::SpeechStart { .. } => {
                        last_ui_rms_emit = Instant::now();
                        ui.try_send(UiCmd::SetAudioActivity {
                            rms: 0.22,
                            speaking: true,
                        });
                    }
                    AudioEvent::Frames(frames) => {
                        if last_ui_rms_emit.elapsed() >= Duration::from_millis(40) {
                            let rms = compute_pcm_rms_i16(&frames);
                            ui.try_send(UiCmd::SetAudioActivity {
                                rms,
                                speaking: true,
                            });
                            last_ui_rms_emit = Instant::now();
                        }
                        let _ = cmd_stt_tx.try_send(CmdSttMsg::Frames(frames));
                    }
                    AudioEvent::SpeechDiscarded => {
                        let _ = cmd_stt_tx.try_send(CmdSttMsg::Reset);
                        ui.try_send(UiCmd::SetAudioActivity {
                            rms: 0.0,
                            speaking: false,
                        });
                        ui.try_send(UiCmd::SetPartial(String::new()));
                    }
                    AudioEvent::SpeechEnd { t, utterance } => {
                        let _ = cmd_stt_tx.send(CmdSttMsg::Finalize(t));
                        ui.try_send(UiCmd::SetAudioActivity {
                            rms: 0.0,
                            speaking: false,
                        });
                        if learn_session.is_none() {
                            let mode = sm.mode_summary();
                            if mode == ModeSummary::Dictation {
                                let eff_lang = if ModelsManifest::is_phowhisper(
                                    &bundle.settings.dictation.whisper_model,
                                ) {
                                    LangChoice::Vi
                                } else {
                                    sm.dictation_lang()
                                };
                                if dict_tx
                                    .try_send(DictMsg::Utterance {
                                        pcm: utterance,
                                        lang: eff_lang,
                                        for_command_fallback: false,
                                    })
                                    .is_err()
                                {
                                    warn!("Dictation queue full (3); please speak more slowly");
                                    ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                                }
                            } else if mode == ModeSummary::Command
                                && bundle.settings.dictation.experimental_whisper_commands
                            {
                                last_cmd_utterance = Some(utterance);
                            } else {
                                last_cmd_utterance = None;
                            }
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
                        current_mic_status = status.clone();
                        ui.try_send(UiCmd::SetMicStatus(status));
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
                    }
                    AudioEvent::Recovered { device_name } => {
                        info!(device = %device_name, "Audio recovered");
                        let st = MicStatus::Ok { device_name };
                        current_mic_status = st.clone();
                        ui.try_send(UiCmd::SetMicStatus(st));
                        ui.try_send(UiCmd::PlayBeep(BeepKind::Ok));
                    }
                    AudioEvent::Level { rms, vad } => {
                        if ipc_broadcaster.has_mic_level_subscriber() {
                            ipc_broadcaster.broadcast_mic_level(rms, vad);
                        }
                        if matches!(
                            sm.mode_summary(),
                            ModeSummary::Command | ModeSummary::Dictation | ModeSummary::Confirm
                        ) && last_ui_rms_emit.elapsed() >= Duration::from_millis(40)
                        {
                            ui.try_send(UiCmd::SetAudioActivity { rms, speaking: vad });
                            last_ui_rms_emit = Instant::now();
                        }
                    }
                }
            }

            recv(ui_ev_rx) -> msg => {
                let Ok(ev) = msg else { break };
                match ev {
                    UiEvent::TrayAction(action) => {
                        let now = Instant::now();
                        match action {
                            TrayAction::ToggleSleepWake => {
                                let eff = if sm.mode_summary() == ModeSummary::Sleeping {
                                    sm.on_wake(now)
                                } else {
                                    sm.set_mode_from_tray(TargetMode::Sleeping, now)
                                };
                                apply_effects(
                                    eff, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                    &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                    &mut pending_execs,
                                );
                            }
                            TrayAction::SetMode(target) => {
                                let eff = sm.set_mode_from_tray(target, now);
                                apply_effects(
                                    eff, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                    &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                    &mut pending_execs,
                                );
                            }
                            TrayAction::SetLanguage(lang) => {
                                let eff = sm.set_language_from_tray(lang);
                                apply_effects(
                                    eff, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                    &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                    &mut pending_execs,
                                );
                            }
                            TrayAction::TogglePauseMic => {
                                let eff = sm.toggle_pause(now);
                                let paused = sm.mode_summary() == ModeSummary::Paused;
                                let _ = sup_ctrl.send(SupervisorControl::SetPaused(paused));
                                if paused {
                                    pending_execs.clear();
                                    ui.try_send(UiCmd::ClearAgentEffects);
                                }
                                let st = if paused {
                                    MicStatus::Paused
                                } else {
                                    MicStatus::Ok { device_name: bundle.settings.audio.device_id.clone() }
                                };
                                current_mic_status = st.clone();
                                ui.try_send(UiCmd::SetMicStatus(st));
                                apply_effects(
                                    eff, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                    &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                    &mut pending_execs,
                                );
                            }
                            TrayAction::OpenSettings => {
                                launch_or_focus_settings(&ipc_broadcaster);
                            }
                            TrayAction::Quit => {
                                info!("Quit requested from System Tray");
                                break;
                            }
                        }
                    }
                    UiEvent::CaretakerHotkeyPressed => {
                        let now = Instant::now();
                        let eff = sm.toggle_pause(now);
                        let paused = sm.mode_summary() == ModeSummary::Paused;
                        let _ = sup_ctrl.send(SupervisorControl::SetPaused(paused));
                        if paused {
                            pending_execs.clear();
                            ui.try_send(UiCmd::ClearAgentEffects);
                        }
                        info!(paused, "Caretaker pause hotkey triggered");
                        let st = if paused {
                            MicStatus::Paused
                        } else {
                            MicStatus::Ok { device_name: bundle.settings.audio.device_id.clone() }
                        };
                        current_mic_status = st.clone();
                        ui.try_send(UiCmd::SetMicStatus(st));
                        apply_effects(
                            eff, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                            &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                            &mut pending_execs,
                        );
                    }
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
                            pending_execs.clear();
                            ui.try_send(UiCmd::ClearAgentEffects);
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

            recv(ipc_req_rx) -> msg => {
                let Ok(env) = msg else { break };
                let resp = handle_ipc_request(
                    env.client_id,
                    env.req,
                    paths,
                    &mut bundle,
                    &mut matcher,
                    &mut sm,
                    &current_mic_status,
                    &whisper_loaded,
                    &cmd_stt_tx,
                    &dict_tx,
                    &exec_tx,
                    &sup_ctrl,
                    &ui,
                    &ipc_broadcaster,
                    &mut learn_session,
                    &mut pending_execs,
                );
                let _ = env.reply_tx.send(resp);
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
                        // Phiên "Học cách tôi nói" (mục 5.7) ưu tiên thu 3 lần nói free-form.
                        if let Some(ref mut ls) = learn_session {
                            if let Some(c) = candidates.iter().find(|c| c.lang == ls.lang) {
                                let sample = normalize_text(&c.text);
                                if !sample.is_empty() && sample != "[unk]" {
                                    ls.samples.push(sample.clone());
                                    let collected = ls.samples.len() as u8;
                                    ipc_broadcaster.broadcast_event(IpcEvent::LearnProgress {
                                        command_id: ls.command_id.clone(),
                                        collected,
                                        total: ls.reps,
                                        last_sample: sample,
                                    });
                                    ui.try_send(UiCmd::PlayBeep(BeepKind::Ok));

                                    if collected >= ls.reps {
                                        let suggested = pick_most_common(&ls.samples);
                                        let oov = check_oov_via_stt(&cmd_stt_tx, ls.lang, &suggested);
                                        ipc_broadcaster.broadcast_event(IpcEvent::LearnResult {
                                            command_id: ls.command_id.clone(),
                                            samples: ls.samples.clone(),
                                            suggested,
                                            oov,
                                        });
                                        learn_session = None;
                                        push_mode_grammars(&bundle, sm.mode_summary(), &cmd_stt_tx);
                                    }
                                }
                            }
                            continue;
                        }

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
                                    effects, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                    &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                    &mut pending_execs,
                                );
                            }
                        } else if mode != ModeSummary::Paused {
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
                                    last_cmd_utterance = None;
                                    info!(lang = lang.as_code(), id = %id, text = %text, mean_conf, latency_ms, "Command matched");
                                    ui.try_send(UiCmd::SetLastCommand(text));
                                    let effects = sm.on_command(&id, dangerous, action, now);
                                    apply_effects(
                                        effects, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                        &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                        &mut pending_execs,
                                    );
                                }
                                ArbitrationDecision::BelowThreshold { lang, text, mean_conf } => {
                                    info!(lang = lang.as_code(), text = %text, mean_conf, "Command below threshold");
                                    ui.try_send(UiCmd::SetPartial(String::new()));
                                    if mode == ModeSummary::Command
                                        && bundle.settings.dictation.experimental_whisper_commands
                                        && let Some(pcm) = last_cmd_utterance.take()
                                    {
                                        let _ = dict_tx.try_send(DictMsg::Utterance {
                                            pcm,
                                            lang: LangChoice::Vi,
                                            for_command_fallback: true,
                                        });
                                    } else if mode != ModeSummary::Dictation {
                                        ui.try_send(UiCmd::PlayBeep(BeepKind::Unknown));
                                    }
                                }
                                ArbitrationDecision::Unknown => {
                                    ui.try_send(UiCmd::SetPartial(String::new()));
                                    if mode == ModeSummary::Command
                                        && bundle.settings.dictation.experimental_whisper_commands
                                        && let Some(pcm) = last_cmd_utterance.take()
                                    {
                                        let _ = dict_tx.try_send(DictMsg::Utterance {
                                            pcm,
                                            lang: LangChoice::Vi,
                                            for_command_fallback: true,
                                        });
                                    } else if mode != ModeSummary::Dictation {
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
                    DictOut::Result {
                        text,
                        for_command_fallback: true,
                    } => {
                        let mode = sm.mode_summary();
                        if mode != ModeSummary::Command {
                            continue;
                        }
                        if let Some(m) = matcher.match_text(Lang::Vi, mode, &text)
                            && let Ok(action) = Action::from_spec(&m.command.action, &m.slots)
                        {
                            info!(
                                id = %m.command.id,
                                text = %text,
                                "Experimental Whisper/PhoWhisper fallback command matched"
                            );
                            ui.try_send(UiCmd::SetLastCommand(text));
                            let effects = sm.on_command(
                                &m.command.id,
                                m.command.dangerous,
                                action,
                                Instant::now(),
                            );
                            apply_effects(
                                effects, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                                &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                                &mut pending_execs,
                            );
                        } else {
                            ui.try_send(UiCmd::PlayBeep(BeepKind::Unknown));
                        }
                    }
                    DictOut::Result {
                        text,
                        for_command_fallback: false,
                    } => {
                        if sm.mode_summary() != ModeSummary::Dictation {
                            continue;
                        }
                        let post_lang = if ModelsManifest::is_phowhisper(
                            &bundle.settings.dictation.whisper_model,
                        ) {
                            LangChoice::Vi
                        } else {
                            sm.dictation_lang()
                        };
                        match dictation_post.process(&text, post_lang) {
                            DictationOutput::Text(clean) => {
                                info!(text = %clean, "Dictation typing");
                                ui.try_send(UiCmd::SetLastCommand(clean.clone()));
                                if bundle.settings.overlay.agent_effects_enabled {
                                    let (cx, cy) = current_cursor_pos();
                                    ui.try_send(UiCmd::TriggerAgentImpact(AgentImpactEvent {
                                        x: cx,
                                        y: cy,
                                        kind: AgentStepKind::KeyOrMacro,
                                        label: if bundle.settings.general.ui_language == Lang::Vi {
                                            "Đọc chính tả".to_string()
                                        } else {
                                            "Dictating".to_string()
                                        },
                                    }));
                                }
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
                        ui.try_send(UiCmd::SetLastCommand(err.clone()));
                        if err.contains("AVX2") {
                            ui.try_send(UiCmd::Speak {
                                text: "CPU không hỗ trợ AVX2, tính năng đọc chính tả bị vô hiệu hóa."
                                    .to_string(),
                                lang: bundle.settings.general.ui_language,
                            });
                        }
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
                let _ = apply_config_reload(
                    paths,
                    &mut bundle,
                    &mut matcher,
                    &mut sm,
                    &cmd_stt_tx,
                    &dict_tx,
                    &exec_tx,
                    &sup_ctrl,
                    &ui,
                );
            }

            recv(ticker) -> _ => {
                let now = Instant::now();
                let effects = sm.on_tick(now);
                if !effects.is_empty() {
                    apply_effects(
                        effects, &mut sm, &bundle, &cmd_stt_tx, &exec_tx,
                        &sup_ctrl, &ui, &ipc_broadcaster, &mut dictation_post, &mut grid_session,
                        &mut pending_execs,
                    );
                }

                // EcoQoS: chỉ bật khi ở chế độ Sleeping kéo dài >= 15 giây, tắt ngay khi thức.
                if sm.mode_summary() == ModeSummary::Sleeping {
                    let since = *sleeping_since.get_or_insert(now);
                    if !eco_qos_active && now.duration_since(since) >= Duration::from_secs(15) {
                        power::set_eco_qos(true);
                        eco_qos_active = true;
                    }
                } else {
                    sleeping_since = None;
                    if eco_qos_active {
                        power::set_eco_qos(false);
                        eco_qos_active = false;
                    }
                }

                if last_whisper_idle_check.elapsed() >= Duration::from_secs(30) {
                    let _ = dict_tx.try_send(DictMsg::CheckIdle);
                    last_whisper_idle_check = now;
                }
            }
        }
    }

    // Dừng sạch mọi thread.
    if eco_qos_active {
        power::set_eco_qos(false);
    }
    ipc_shutdown.store(true, Ordering::Release);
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

#[allow(clippy::too_many_arguments)]
fn apply_config_reload(
    paths: &VocalisPaths,
    bundle: &mut ConfigBundle,
    matcher: &mut CommandMatcher,
    sm: &mut ModeStateMachine,
    cmd_stt_tx: &Sender<CmdSttMsg>,
    dict_tx: &Sender<DictMsg>,
    exec_tx: &Sender<ExecMsg>,
    sup_ctrl: &Sender<SupervisorControl>,
    ui: &UiOverlayHandle,
) -> Result<Vec<String>, String> {
    match try_load_bundle(paths) {
        Ok(new_bundle) => {
            let mut warnings = Vec::new();
            for issue in &new_bundle.issues {
                warn!(?issue, "Hot-reload command validation warning");
                warnings.push(format!("{issue:?}"));
            }

            // Chỉ ghi HKCU\...\Run khi người dùng thay đổi cờ `start_with_windows` trong Settings.
            if new_bundle.settings.general.start_with_windows
                != bundle.settings.general.start_with_windows
                && let Err(err) =
                    autostart::apply_autostart(new_bundle.settings.general.start_with_windows)
            {
                warn!(error = %err, "Failed to update start_with_windows registry");
                warnings.push(err.to_string());
            }

            if new_bundle.settings.general.caretaker_pause_hotkey
                != bundle.settings.general.caretaker_pause_hotkey
            {
                ui.try_send(UiCmd::UpdateCaretakerHotkey(
                    new_bundle.settings.general.caretaker_pause_hotkey.clone(),
                ));
            }

            if new_bundle.settings.audio.device_id != bundle.settings.audio.device_id
                || new_bundle.settings.audio.fallback_to_default
                    != bundle.settings.audio.fallback_to_default
            {
                let _ = sup_ctrl.send(SupervisorControl::SetDevice {
                    device_id: new_bundle.settings.audio.device_id.clone(),
                    fallback_to_default: new_bundle.settings.audio.fallback_to_default,
                });
            }

            *matcher = CommandMatcher::new(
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
                theme: OverlayTheme::from_str_lossy(&new_bundle.settings.overlay.theme),
                high_contrast: new_bundle.settings.overlay.high_contrast,
                follow_system_hc: new_bundle.settings.overlay.follow_system_high_contrast,
            });
            ui.try_send(UiCmd::UpdateAgentEffectStyle(build_agent_fx_style(
                &new_bundle.settings,
            )));
            let _ = sup_ctrl.send(SupervisorControl::SetSensitivity(
                new_bundle.settings.audio.vad_sensitivity,
            ));
            let _ = exec_tx.send(ExecMsg::UpdateConfig(build_executor_config(
                &new_bundle.settings,
            )));
            let new_whisper_cfg = build_whisper_config(paths, &new_bundle);
            let _ = dict_tx.try_send(DictMsg::UpdateConfig(new_whisper_cfg));
            *bundle = new_bundle;
            push_mode_grammars(bundle, sm.mode_summary(), cmd_stt_tx);
            ui.try_send(UiCmd::PlayBeep(BeepKind::Ok));
            info!(
                commands = bundle.commands.len(),
                "Config hot-reloaded successfully"
            );
            Ok(warnings)
        }
        Err(err_msg) => {
            error!(error = %err_msg, "Hot-reload failed; keeping previous valid config");
            ui.try_send(UiCmd::SetLastCommand(err_msg.clone()));
            ui.try_send(UiCmd::ShowTrayBalloon {
                title: "Vocalis — Lỗi cấu hình TOML".to_string(),
                message: err_msg.clone(),
            });
            ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
            Err(err_msg)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_ipc_request(
    client_id: u64,
    req: core_common::IpcRequest,
    paths: &VocalisPaths,
    bundle: &mut ConfigBundle,
    matcher: &mut CommandMatcher,
    sm: &mut ModeStateMachine,
    mic_status: &MicStatus,
    whisper_loaded: &Arc<AtomicBool>,
    cmd_stt_tx: &Sender<CmdSttMsg>,
    dict_tx: &Sender<DictMsg>,
    exec_tx: &Sender<ExecMsg>,
    sup_ctrl: &Sender<SupervisorControl>,
    ui: &UiOverlayHandle,
    broadcaster: &IpcBroadcaster,
    learn_session: &mut Option<LearnSession>,
    pending_execs: &mut VecDeque<PendingAgentExec>,
) -> IpcResponse {
    let id = req.id;
    match req.cmd {
        IpcCommand::GetStatus => {
            let dto = EngineStatusDto {
                mode: sm.mode_summary(),
                ui_language: bundle.settings.general.ui_language,
                dictation_language: sm.dictation_lang(),
                mic: mic_status.clone(),
                whisper_loaded: whisper_loaded.load(Ordering::Acquire),
                whisper_model: bundle.settings.dictation.whisper_model.clone(),
                active_device: bundle.settings.audio.device_id.clone(),
            };
            IpcResponse::ok_value(id, &dto)
        }
        IpcCommand::ListDevices => match CpalDeviceEnumerator.list_input_devices() {
            Ok(devs) => {
                let dtos: Vec<DeviceDto> = devs
                    .into_iter()
                    .map(|d| DeviceDto {
                        id: d.id,
                        name: d.name,
                        is_default: d.is_default,
                    })
                    .collect();
                IpcResponse::ok_value(id, &dtos)
            }
            Err(e) => IpcResponse::err(id, e.to_string()),
        },
        IpcCommand::SetDevice { device_id } => {
            bundle.settings.audio.device_id = device_id.clone();
            let _ = sup_ctrl.send(SupervisorControl::SetDevice {
                device_id,
                fallback_to_default: bundle.settings.audio.fallback_to_default,
            });
            IpcResponse::ok_empty(id)
        }
        IpcCommand::SubscribeMicLevel { enabled } => {
            broadcaster.set_mic_level_subscription(client_id, enabled);
            let any = broadcaster.has_mic_level_subscriber();
            let _ = sup_ctrl.send(SupervisorControl::SetEmitLevels(any));
            IpcResponse::ok_empty(id)
        }
        IpcCommand::SetVadSensitivity { sensitivity } => {
            let s = sensitivity.min(100);
            bundle.settings.audio.vad_sensitivity = s;
            let _ = sup_ctrl.send(SupervisorControl::SetSensitivity(s));
            IpcResponse::ok_empty(id)
        }
        IpcCommand::StartLearnPhrase {
            command_id,
            lang,
            reps,
        } => {
            let reps = reps.clamp(1, 5);
            *learn_session = Some(LearnSession {
                command_id,
                lang,
                reps,
                samples: Vec::with_capacity(usize::from(reps)),
            });
            let _ = cmd_stt_tx.send(CmdSttMsg::SetFreeForm(lang));
            IpcResponse::ok_empty(id)
        }
        IpcCommand::CancelLearnPhrase => {
            *learn_session = None;
            push_mode_grammars(bundle, sm.mode_summary(), cmd_stt_tx);
            IpcResponse::ok_empty(id)
        }
        IpcCommand::TestCommand { phrase, lang } => {
            let matched = matcher.match_text(lang, ModeSummary::Command, &phrase);
            let oov = check_oov_via_stt(cmd_stt_tx, lang, &phrase);
            let dto = TestCommandDto {
                matched_id: matched.as_ref().map(|m| m.command.id.clone()),
                slots: matched
                    .map(|m| m.slots.into_iter().map(|(k, v)| (k, v as i32)).collect())
                    .unwrap_or_default(),
                oov,
            };
            IpcResponse::ok_value(id, &dto)
        }
        IpcCommand::ReloadConfig => match apply_config_reload(
            paths, bundle, matcher, sm, cmd_stt_tx, dict_tx, exec_tx, sup_ctrl, ui,
        ) {
            Ok(warnings) => IpcResponse::ok_value(id, &ReloadConfigDto { warnings }),
            Err(err) => IpcResponse::err(id, err),
        },
        IpcCommand::RunBenchmark { model } => {
            let Some(model_path) = ModelsManifest::resolve_whisper_path(paths, &model) else {
                return IpcResponse::err(
                    id,
                    format!(
                        "Chưa có file model Whisper '{model}'. Hãy tải hoặc nhập ở trang Model."
                    ),
                );
            };
            let pcm: Vec<i16> = (0..16_000 * 5)
                .map(|i| {
                    let s =
                        (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 16_000.0).sin() * 0.05;
                    (s * 32767.0) as i16
                })
                .collect();
            let t0 = Instant::now();
            match benchmark_whisper(&model_path, &pcm, LangChoice::Vi, 0) {
                Ok(report) => {
                    let dto = BenchmarkDto {
                        model: report.model_name,
                        rtf: f64::from(report.rtf),
                        recommend: report.recommended_tier.to_string(),
                        elapsed_ms: t0.elapsed().as_millis() as u64,
                    };
                    IpcResponse::ok_value(id, &dto)
                }
                Err(e) => IpcResponse::err(id, e.to_string()),
            }
        }
        IpcCommand::OpenSettings => {
            launch_or_focus_settings(broadcaster);
            IpcResponse::ok_empty(id)
        }
        IpcCommand::PreviewAgentDemo => {
            let monitors = enum_monitors();
            let mon = monitor_for_cursor(&monitors);
            let origin = current_cursor_pos();
            let r = mon.work_rect;
            let w = r.width().max(400);
            let h = r.height().max(300);

            let wp1 = (r.left + (w * 32) / 100, r.top + (h * 42) / 100);
            let wp2 = (r.left + (w * 64) / 100, r.top + (h * 34) / 100);
            let wp3 = (r.left + (w * 54) / 100, r.top + (h * 64) / 100);
            let is_vi = bundle.settings.general.ui_language == Lang::Vi;
            let preview_ms = bundle.settings.overlay.agent_preview_ms.clamp(450, 1200);

            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![
                    AgentWaypoint {
                        x: wp1.0,
                        y: wp1.1,
                        kind: AgentStepKind::Move,
                        label: if is_vi {
                            "Điểm 1 · Di chuyển".to_string()
                        } else {
                            "Step 1 · Move".to_string()
                        },
                    },
                    AgentWaypoint {
                        x: wp2.0,
                        y: wp2.1,
                        kind: AgentStepKind::Drag,
                        label: if is_vi {
                            "Điểm 2 · Kéo thả".to_string()
                        } else {
                            "Step 2 · Drag".to_string()
                        },
                    },
                    AgentWaypoint {
                        x: wp3.0,
                        y: wp3.1,
                        kind: AgentStepKind::DoubleClick,
                        label: if is_vi {
                            "Điểm 3 · Nhấp đúp".to_string()
                        } else {
                            "Step 3 · Double click".to_string()
                        },
                    },
                ],
                action_title: if is_vi {
                    "Xem thử lộ trình Agent".to_string()
                } else {
                    "Agent Trajectory Demo".to_string()
                },
                preview_ms,
            };
            ui.try_send(UiCmd::PreviewAgentPlan(plan));

            let base = Instant::now();
            pending_execs.push_back(PendingAgentExec {
                run_at: base + Duration::from_millis(u64::from(preview_ms)),
                action: None,
                impact: Some(AgentImpactEvent {
                    x: wp1.0,
                    y: wp1.1,
                    kind: AgentStepKind::Click,
                    label: if is_vi {
                        "Điểm 1 · Đã chọn".to_string()
                    } else {
                        "Step 1 · Selected".to_string()
                    },
                }),
            });
            pending_execs.push_back(PendingAgentExec {
                run_at: base + Duration::from_millis(u64::from(preview_ms) + 220),
                action: None,
                impact: Some(AgentImpactEvent {
                    x: wp2.0,
                    y: wp2.1,
                    kind: AgentStepKind::Drag,
                    label: if is_vi {
                        "Điểm 2 · Kéo thả".to_string()
                    } else {
                        "Step 2 · Drag".to_string()
                    },
                }),
            });
            pending_execs.push_back(PendingAgentExec {
                run_at: base + Duration::from_millis(u64::from(preview_ms) + 460),
                action: None,
                impact: Some(AgentImpactEvent {
                    x: wp3.0,
                    y: wp3.1,
                    kind: AgentStepKind::DoubleClick,
                    label: if is_vi {
                        "Điểm 3 · Nhấp đúp".to_string()
                    } else {
                        "Step 3 · Double click".to_string()
                    },
                }),
            });
            IpcResponse::ok_empty(id)
        }
    }
}

fn check_oov_via_stt(cmd_stt_tx: &Sender<CmdSttMsg>, lang: Lang, phrase: &str) -> Vec<String> {
    let (tx, rx) = bounded(1);
    let _ = cmd_stt_tx.send(CmdSttMsg::CheckOov {
        lang,
        phrase: phrase.to_string(),
        reply: tx,
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default()
}

fn pick_most_common(samples: &[String]) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for s in samples {
        *counts.entry(s.as_str()).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(s, _)| s.to_string())
        .unwrap_or_default()
}

/// Khởi chạy tiến trình riêng `vocalis-settings.exe` (ADR-03), hoặc đưa cửa sổ lên trước nếu đang mở.
fn launch_or_focus_settings(broadcaster: &IpcBroadcaster) {
    if broadcaster.connected_count() > 0 {
        broadcaster.broadcast_event(IpcEvent::SettingsNav {
            action: SettingsNavAction::FocusWindow,
        });
        return;
    }

    let settings_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("vocalis-settings.exe")))
        .unwrap_or_else(|| std::path::PathBuf::from("vocalis-settings.exe"));

    match Command::new(&settings_exe).spawn() {
        Ok(_) => info!(exe = %settings_exe.display(), "Launched vocalis-settings.exe"),
        Err(err) => warn!(
            exe = %settings_exe.display(),
            error = %err,
            "Failed to launch vocalis-settings.exe"
        ),
    }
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
    broadcaster: &IpcBroadcaster,
    dictation_post: &mut DictationPostProcessor,
    grid_session: &mut Option<GridSession>,
    pending_execs: &mut VecDeque<PendingAgentExec>,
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
                if new_mode != ModeSummary::Paused {
                    push_mode_grammars(bundle, new_mode, cmd_stt_tx);
                }

                if new_mode == ModeSummary::Grid {
                    let origin = current_cursor_pos();
                    let gs = GridSession::open_on_cursor(&bundle.settings);
                    let (cx, cy) = gs.model.target_point();
                    ui.try_send(UiCmd::ShowGrid {
                        data: gs.render_data(&bundle.settings),
                        requested_at: Instant::now(),
                    });
                    let title = if bundle.settings.general.ui_language == Lang::Vi {
                        "Lưới chuột".to_string()
                    } else {
                        "Mouse grid".to_string()
                    };
                    schedule_agent_move(
                        origin,
                        (cx, cy),
                        AgentStepKind::Move,
                        title,
                        bundle.settings.overlay.agent_preview_ms.min(180),
                        &bundle.settings,
                        ui,
                        exec_tx,
                        pending_execs,
                    );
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
                pending_execs.clear();
                ui.try_send(UiCmd::ClearAgentEffects);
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
                    broadcaster,
                    dictation_post,
                    grid_session,
                    pending_execs,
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
    broadcaster: &IpcBroadcaster,
    dictation_post: &mut DictationPostProcessor,
    grid_session: &mut Option<GridSession>,
    pending_execs: &mut VecDeque<PendingAgentExec>,
) {
    let is_vi = bundle.settings.general.ui_language == Lang::Vi;
    let preview_ms = bundle.settings.overlay.agent_preview_ms.min(1_200);

    match action {
        Action::Grid { op } => {
            if let Some(gs) = grid_session.as_mut() {
                let origin = current_cursor_pos();
                let label = match &op {
                    GridOp::Select(n) => {
                        if is_vi {
                            format!("Ô {n}")
                        } else {
                            format!("Cell {n}")
                        }
                    }
                    GridOp::NudgeLeft => {
                        if is_vi {
                            "Nhích trái".to_string()
                        } else {
                            "Nudge left".to_string()
                        }
                    }
                    GridOp::NudgeRight => {
                        if is_vi {
                            "Nhích phải".to_string()
                        } else {
                            "Nudge right".to_string()
                        }
                    }
                    GridOp::NudgeUp => {
                        if is_vi {
                            "Nhích lên".to_string()
                        } else {
                            "Nudge up".to_string()
                        }
                    }
                    GridOp::NudgeDown => {
                        if is_vi {
                            "Nhích xuống".to_string()
                        } else {
                            "Nudge down".to_string()
                        }
                    }
                    GridOp::Back => {
                        if is_vi {
                            "Quay lại".to_string()
                        } else {
                            "Grid back".to_string()
                        }
                    }
                    GridOp::Monitor(idx) => {
                        if is_vi {
                            format!("Màn hình {idx}")
                        } else {
                            format!("Monitor {idx}")
                        }
                    }
                };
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
                    schedule_agent_move(
                        origin,
                        (x, y),
                        AgentStepKind::Move,
                        label,
                        preview_ms.min(160),
                        &bundle.settings,
                        ui,
                        exec_tx,
                        pending_execs,
                    );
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
                if bundle.settings.overlay.agent_effects_enabled {
                    ui.try_send(UiCmd::TriggerAgentImpact(AgentImpactEvent {
                        x: pt.0,
                        y: pt.1,
                        kind: AgentStepKind::Drag,
                        label: if is_vi {
                            "Đánh dấu điểm kéo".to_string()
                        } else {
                            "Drag point marked".to_string()
                        },
                    }));
                }
            }
        }
        Action::DragDrop => {
            if let Some(gs) = grid_session.as_mut()
                && let Some((mx, my)) = gs.model.take_drag_mark()
            {
                let origin = current_cursor_pos();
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
                    broadcaster,
                    dictation_post,
                    grid_session,
                    pending_execs,
                );

                let smooth = bundle.settings.overlay.agent_effects_enabled;
                let mut steps = Vec::new();
                push_move_steps(&mut steps, origin, (mx, my), smooth);
                steps.push(Action::Delay { ms: 30 });
                steps.push(Action::MouseDown {
                    button: MouseButton::Left,
                });
                steps.push(Action::Delay { ms: 60 });
                push_move_steps(&mut steps, (mx, my), (tx, ty), smooth);
                steps.push(Action::Delay { ms: 60 });
                steps.push(Action::MouseUp {
                    button: MouseButton::Left,
                });
                let drag_seq = Action::Sequence { steps };

                let title = if is_vi {
                    "Kéo thả".to_string()
                } else {
                    "Drag & drop".to_string()
                };
                if bundle.settings.overlay.agent_effects_enabled {
                    let plan = AgentPlanPreview {
                        origin,
                        waypoints: vec![
                            AgentWaypoint {
                                x: mx,
                                y: my,
                                kind: AgentStepKind::Drag,
                                label: if is_vi {
                                    "Giữ chuột".to_string()
                                } else {
                                    "Grab".to_string()
                                },
                            },
                            AgentWaypoint {
                                x: tx,
                                y: ty,
                                kind: AgentStepKind::Drag,
                                label: if is_vi {
                                    "Thả tại đây".to_string()
                                } else {
                                    "Drop here".to_string()
                                },
                            },
                        ],
                        action_title: title.clone(),
                        preview_ms,
                    };
                    let impact = AgentImpactEvent {
                        x: tx,
                        y: ty,
                        kind: AgentStepKind::Drag,
                        label: title,
                    };
                    dispatch_preview_and_exec(
                        plan,
                        drag_seq,
                        Some(impact),
                        preview_ms,
                        ui,
                        exec_tx,
                        pending_execs,
                    );
                } else {
                    let _ = exec_tx.send(ExecMsg::Action(drag_seq));
                }
            }
        }
        Action::Click { button, count } if grid_session.is_some() => {
            let origin = current_cursor_pos();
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
                broadcaster,
                dictation_post,
                grid_session,
                pending_execs,
            );
            if let Some((x, y)) = target_pt {
                let smooth = bundle.settings.overlay.agent_effects_enabled;
                let mut steps = Vec::new();
                push_move_steps(&mut steps, origin, (x, y), smooth);
                steps.push(Action::Delay { ms: 15 });
                steps.push(Action::Click { button, count });
                let seq = Action::Sequence { steps };

                if bundle.settings.overlay.agent_effects_enabled {
                    let (kind, title) = describe_click(button, count, is_vi);
                    let plan = AgentPlanPreview {
                        origin,
                        waypoints: vec![AgentWaypoint {
                            x,
                            y,
                            kind,
                            label: title.clone(),
                        }],
                        action_title: title.clone(),
                        preview_ms,
                    };
                    let impact = AgentImpactEvent {
                        x,
                        y,
                        kind,
                        label: title,
                    };
                    dispatch_preview_and_exec(
                        plan,
                        seq,
                        Some(impact),
                        preview_ms,
                        ui,
                        exec_tx,
                        pending_execs,
                    );
                } else {
                    let _ = exec_tx.send(ExecMsg::Action(seq));
                }
            }
        }
        Action::Builtin {
            name: BuiltinCmd::OpenSettings,
        } => {
            launch_or_focus_settings(broadcaster);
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
            "settings_next_page" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::NextPage,
            }),
            "settings_prev_page" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::PrevPage,
            }),
            "settings_page_general" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToGeneral,
            }),
            "settings_page_audio" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToAudio,
            }),
            "settings_page_language" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToLanguage,
            }),
            "settings_page_commands" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToCommands,
            }),
            "settings_page_models" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToModels,
            }),
            "settings_page_accessibility" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::GoToAccessibility,
            }),
            "settings_save" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::Save,
            }),
            "settings_close" => broadcaster.broadcast_event(IpcEvent::SettingsNav {
                action: SettingsNavAction::Close,
            }),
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
            if !bundle.settings.overlay.agent_effects_enabled {
                let _ = exec_tx.send(ExecMsg::Action(other));
                return;
            }
            let origin = current_cursor_pos();
            let (plan, impact, exec_action, delay_ms) =
                build_plan_for_action(other, origin, is_vi, preview_ms);
            dispatch_preview_and_exec(
                plan,
                exec_action,
                Some(impact),
                delay_ms,
                ui,
                exec_tx,
                pending_execs,
            );
        }
    }
}

fn describe_click(button: MouseButton, count: u8, is_vi: bool) -> (AgentStepKind, String) {
    match (button, count) {
        (MouseButton::Right, _) => (
            AgentStepKind::RightClick,
            if is_vi {
                "Nhấp phải".to_string()
            } else {
                "Right click".to_string()
            },
        ),
        (MouseButton::Middle, _) => (
            AgentStepKind::Click,
            if is_vi {
                "Nhấp giữa".to_string()
            } else {
                "Middle click".to_string()
            },
        ),
        (MouseButton::Left, c) if c >= 2 => (
            AgentStepKind::DoubleClick,
            if is_vi {
                "Nhấp đúp".to_string()
            } else {
                "Double click".to_string()
            },
        ),
        _ => (
            AgentStepKind::Click,
            if is_vi {
                "Nhấp chuột".to_string()
            } else {
                "Click".to_string()
            },
        ),
    }
}

fn push_move_steps(steps: &mut Vec<Action>, from: (i32, i32), to: (i32, i32), smooth: bool) {
    if !smooth {
        steps.push(Action::Move {
            x: to.0,
            y: to.1,
            relative: false,
        });
        return;
    }
    let pts = sample_smooth_path(from, to, 8);
    let last_idx = pts.len().saturating_sub(1);
    for (i, (px, py)) in pts.into_iter().enumerate() {
        steps.push(Action::Move {
            x: px,
            y: py,
            relative: false,
        });
        if i < last_idx {
            steps.push(Action::Delay { ms: 9 });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn schedule_agent_move(
    origin: (i32, i32),
    target: (i32, i32),
    kind: AgentStepKind,
    title: String,
    delay_ms: u32,
    settings: &Settings,
    ui: &UiOverlayHandle,
    exec_tx: &Sender<ExecMsg>,
    pending_execs: &mut VecDeque<PendingAgentExec>,
) {
    if !settings.overlay.agent_effects_enabled {
        let _ = exec_tx.send(ExecMsg::Action(Action::Move {
            x: target.0,
            y: target.1,
            relative: false,
        }));
        return;
    }
    let mut steps = Vec::new();
    push_move_steps(&mut steps, origin, target, true);
    let exec_action = if steps.len() == 1 {
        steps.pop().unwrap_or(Action::Move {
            x: target.0,
            y: target.1,
            relative: false,
        })
    } else {
        Action::Sequence { steps }
    };
    let plan = AgentPlanPreview {
        origin,
        waypoints: vec![AgentWaypoint {
            x: target.0,
            y: target.1,
            kind,
            label: title.clone(),
        }],
        action_title: title.clone(),
        preview_ms: delay_ms.max(120),
    };
    let impact = AgentImpactEvent {
        x: target.0,
        y: target.1,
        kind,
        label: title,
    };
    dispatch_preview_and_exec(
        plan,
        exec_action,
        Some(impact),
        delay_ms,
        ui,
        exec_tx,
        pending_execs,
    );
}

fn dispatch_preview_and_exec(
    plan: AgentPlanPreview,
    action: Action,
    impact: Option<AgentImpactEvent>,
    delay_ms: u32,
    ui: &UiOverlayHandle,
    exec_tx: &Sender<ExecMsg>,
    pending_execs: &mut VecDeque<PendingAgentExec>,
) {
    ui.try_send(UiCmd::PreviewAgentPlan(plan));
    if delay_ms == 0 {
        if let Some(imp) = impact {
            ui.try_send(UiCmd::TriggerAgentImpact(imp));
        }
        let _ = exec_tx.send(ExecMsg::Action(action));
    } else {
        pending_execs.push_back(PendingAgentExec {
            run_at: Instant::now() + Duration::from_millis(u64::from(delay_ms)),
            action: Some(action),
            impact,
        });
    }
}

/// Xây dựng kế hoạch gợi ý đường đi & nhãn nổi cho mọi `Action` tổng quát (Click, Move, Scroll, Sequence, Key, Launch...).
fn build_plan_for_action(
    action: Action,
    origin: (i32, i32),
    is_vi: bool,
    preview_ms: u32,
) -> (AgentPlanPreview, AgentImpactEvent, Action, u32) {
    match action {
        Action::Move { x, y, relative } => {
            let target = if relative {
                (origin.0 + x, origin.1 + y)
            } else {
                (x, y)
            };
            let title = if is_vi {
                "Di chuyển chuột".to_string()
            } else {
                "Move pointer".to_string()
            };
            let mut steps = Vec::new();
            push_move_steps(&mut steps, origin, target, true);
            let smooth_action = Action::Sequence { steps };
            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![AgentWaypoint {
                    x: target.0,
                    y: target.1,
                    kind: AgentStepKind::Move,
                    label: title.clone(),
                }],
                action_title: title.clone(),
                preview_ms: preview_ms.max(120),
            };
            let impact = AgentImpactEvent {
                x: target.0,
                y: target.1,
                kind: AgentStepKind::Move,
                label: title,
            };
            (plan, impact, smooth_action, preview_ms)
        }
        Action::Click { button, count } => {
            let (kind, title) = describe_click(button, count, is_vi);
            let d = preview_ms.min(200);
            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![AgentWaypoint {
                    x: origin.0,
                    y: origin.1,
                    kind,
                    label: title.clone(),
                }],
                action_title: title.clone(),
                preview_ms: d.max(120),
            };
            let impact = AgentImpactEvent {
                x: origin.0,
                y: origin.1,
                kind,
                label: title,
            };
            (plan, impact, Action::Click { button, count }, d)
        }
        Action::Scroll { direction, amount } => {
            let (dx, dy, dir_label) = match direction {
                ScrollDir::Up => (0, 1, if is_vi { "Cuộn lên" } else { "Scroll up" }),
                ScrollDir::Down => (
                    0,
                    -1,
                    if is_vi {
                        "Cuộn xuống"
                    } else {
                        "Scroll down"
                    },
                ),
                ScrollDir::Left => (-1, 0, if is_vi { "Cuộn trái" } else { "Scroll left" }),
                ScrollDir::Right => (
                    1,
                    0,
                    if is_vi {
                        "Cuộn phải"
                    } else {
                        "Scroll right"
                    },
                ),
            };
            let title = format!("{dir_label} ×{amount}");
            let kind = AgentStepKind::Scroll { dx, dy };
            let d = preview_ms.min(180);
            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![AgentWaypoint {
                    x: origin.0,
                    y: origin.1,
                    kind,
                    label: title.clone(),
                }],
                action_title: title.clone(),
                preview_ms: d.max(120),
            };
            let impact = AgentImpactEvent {
                x: origin.0,
                y: origin.1,
                kind,
                label: title,
            };
            (plan, impact, Action::Scroll { direction, amount }, d)
        }
        Action::Sequence { steps } => {
            let mut waypoints: Vec<AgentWaypoint> = Vec::new();
            let mut cur = origin;
            let push_or_upgrade = |wps: &mut Vec<AgentWaypoint>,
                                   x: i32,
                                   y: i32,
                                   kind: AgentStepKind,
                                   label: String| {
                if let Some(last) = wps.last_mut()
                    && last.x == x
                    && last.y == y
                    && last.kind == AgentStepKind::Move
                {
                    last.kind = kind;
                    last.label = label;
                    return;
                }
                wps.push(AgentWaypoint { x, y, kind, label });
            };
            for step in &steps {
                match step {
                    Action::Move { x, y, relative } => {
                        cur = if *relative {
                            (cur.0 + x, cur.1 + y)
                        } else {
                            (*x, *y)
                        };
                        waypoints.push(AgentWaypoint {
                            x: cur.0,
                            y: cur.1,
                            kind: AgentStepKind::Move,
                            label: if is_vi {
                                "Di chuyển".to_string()
                            } else {
                                "Move".to_string()
                            },
                        });
                    }
                    Action::Click { button, count } => {
                        let (kind, lbl) = describe_click(*button, *count, is_vi);
                        push_or_upgrade(&mut waypoints, cur.0, cur.1, kind, lbl);
                    }
                    Action::MouseDown { .. } => push_or_upgrade(
                        &mut waypoints,
                        cur.0,
                        cur.1,
                        AgentStepKind::Drag,
                        if is_vi {
                            "Giữ chuột".to_string()
                        } else {
                            "Hold".to_string()
                        },
                    ),
                    Action::MouseUp { .. } => push_or_upgrade(
                        &mut waypoints,
                        cur.0,
                        cur.1,
                        AgentStepKind::Drag,
                        if is_vi {
                            "Thả chuột".to_string()
                        } else {
                            "Release".to_string()
                        },
                    ),
                    Action::Scroll { direction, .. } => {
                        let (dx, dy) = match direction {
                            ScrollDir::Up => (0, 1),
                            ScrollDir::Down => (0, -1),
                            ScrollDir::Left => (-1, 0),
                            ScrollDir::Right => (1, 0),
                        };
                        push_or_upgrade(
                            &mut waypoints,
                            cur.0,
                            cur.1,
                            AgentStepKind::Scroll { dx, dy },
                            if is_vi {
                                "Cuộn".to_string()
                            } else {
                                "Scroll".to_string()
                            },
                        );
                    }
                    Action::Launch { target, .. } => push_or_upgrade(
                        &mut waypoints,
                        cur.0,
                        cur.1,
                        AgentStepKind::Launch,
                        target.clone(),
                    ),
                    _ => {}
                }
            }
            if waypoints.is_empty() {
                waypoints.push(AgentWaypoint {
                    x: origin.0,
                    y: origin.1,
                    kind: AgentStepKind::KeyOrMacro,
                    label: if is_vi {
                        "Chuỗi Macro".to_string()
                    } else {
                        "Macro sequence".to_string()
                    },
                });
            }
            let title = if is_vi {
                format!("Chuỗi lệnh ({} bước)", waypoints.len())
            } else {
                format!("Macro ({} steps)", waypoints.len())
            };
            let last_wp = waypoints.last().cloned().unwrap_or(AgentWaypoint {
                x: origin.0,
                y: origin.1,
                kind: AgentStepKind::KeyOrMacro,
                label: title.clone(),
            });
            let plan = AgentPlanPreview {
                origin,
                waypoints,
                action_title: title.clone(),
                preview_ms: preview_ms.max(180),
            };
            let impact = AgentImpactEvent {
                x: last_wp.x,
                y: last_wp.y,
                kind: last_wp.kind,
                label: title,
            };
            (plan, impact, Action::Sequence { steps }, preview_ms)
        }
        Action::Launch {
            target,
            args,
            working_dir,
        } => {
            let title = if is_vi {
                format!("Mở {target}")
            } else {
                format!("Launch {target}")
            };
            let d = preview_ms.min(200);
            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![AgentWaypoint {
                    x: origin.0,
                    y: origin.1,
                    kind: AgentStepKind::Launch,
                    label: title.clone(),
                }],
                action_title: title.clone(),
                preview_ms: d.max(120),
            };
            let impact = AgentImpactEvent {
                x: origin.0,
                y: origin.1,
                kind: AgentStepKind::Launch,
                label: title,
            };
            (
                plan,
                impact,
                Action::Launch {
                    target,
                    args,
                    working_dir,
                },
                d,
            )
        }
        other => {
            let title = match &other {
                Action::Key { repeat, .. } if *repeat > 1 => {
                    if is_vi {
                        format!("Tổ hợp phím ×{repeat}")
                    } else {
                        format!("Keystroke ×{repeat}")
                    }
                }
                Action::Key { .. } => {
                    if is_vi {
                        "Thực thi phím tắt".to_string()
                    } else {
                        "Send shortcut".to_string()
                    }
                }
                Action::Type { .. } => {
                    if is_vi {
                        "Gõ văn bản".to_string()
                    } else {
                        "Type text".to_string()
                    }
                }
                Action::MouseDown { .. } => {
                    if is_vi {
                        "Giữ chuột".to_string()
                    } else {
                        "Mouse down".to_string()
                    }
                }
                Action::MouseUp { .. } => {
                    if is_vi {
                        "Thả chuột".to_string()
                    } else {
                        "Mouse up".to_string()
                    }
                }
                Action::Repeat { times } => {
                    if is_vi {
                        format!("Lặp lại {times} lần")
                    } else {
                        format!("Repeat {times}x")
                    }
                }
                _ => {
                    if is_vi {
                        "Thực thi lệnh Agent".to_string()
                    } else {
                        "Agent action".to_string()
                    }
                }
            };
            let d = preview_ms.min(160);
            let plan = AgentPlanPreview {
                origin,
                waypoints: vec![AgentWaypoint {
                    x: origin.0,
                    y: origin.1,
                    kind: AgentStepKind::KeyOrMacro,
                    label: title.clone(),
                }],
                action_title: title.clone(),
                preview_ms: d.max(120),
            };
            let impact = AgentImpactEvent {
                x: origin.0,
                y: origin.1,
                kind: AgentStepKind::KeyOrMacro,
                label: title,
            };
            (plan, impact, other, d)
        }
    }
}

fn notify_component_restart(ui: &UiOverlayHandle, lang: Lang, component: &str) {
    error!(component, "Worker thread panicked; restarting component");
    let msg = if lang == Lang::Vi {
        format!("Vocalis gặp lỗi ở {component}, đang khởi động lại thành phần…")
    } else {
        format!("Vocalis encountered an error in {component}, restarting component…")
    };
    ui.try_send(UiCmd::SetLastCommand(msg.clone()));
    ui.try_send(UiCmd::Speak { text: msg, lang });
    ui.try_send(UiCmd::PlayBeep(BeepKind::Error));
}

fn run_cmd_stt_loop(
    mut recs: Vec<VoskCommandRecognizer>,
    rx: Receiver<CmdSttMsg>,
    tx: Sender<CmdSttOut>,
    ui: UiOverlayHandle,
    lang: Lang,
) {
    let mut last_partial = String::new();
    while let Ok(msg) = rx.recv() {
        if matches!(msg, CmdSttMsg::Shutdown) {
            break;
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match msg {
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
            CmdSttMsg::SetFreeForm(target_lang) => {
                last_partial.clear();
                for rec in &mut recs {
                    if rec.lang() == target_lang
                        && let Err(err) = rec.set_free_form()
                    {
                        error!(lang = target_lang.as_code(), error = %err, "Failed to enter free-form Vosk mode");
                    }
                }
            }
            CmdSttMsg::CheckOov {
                lang,
                phrase,
                reply,
            } => {
                let mut oov = Vec::new();
                if let Some(rec) = recs.iter_mut().find(|r| r.lang() == lang) {
                    let norm = normalize_text(&phrase);
                    for word in norm.split_whitespace() {
                        if !rec.has_word(word) && !oov.iter().any(|w| w == word) {
                            oov.push(word.to_string());
                        }
                    }
                }
                let _ = reply.send(oov);
            }
            CmdSttMsg::Shutdown => {}
        }));
        if res.is_err() {
            notify_component_restart(&ui, lang, "Vosk STT");
            for rec in &mut recs {
                rec.reset();
            }
        }
    }
}

fn run_dictation_watchdog(
    cfg: WhisperConfig,
    rx: Receiver<DictMsg>,
    tx: Sender<DictOut>,
    loaded_flag: Arc<AtomicBool>,
    ui: UiOverlayHandle,
    ui_lang: Lang,
) {
    for attempt in 0..=5 {
        let cfg_c = cfg.clone();
        let rx_c = rx.clone();
        let tx_c = tx.clone();
        let lf_c = Arc::clone(&loaded_flag);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            run_dictation_loop(cfg_c, rx_c, tx_c, lf_c);
        }));
        if res.is_ok() {
            break;
        }
        loaded_flag.store(false, Ordering::Release);
        notify_component_restart(&ui, ui_lang, "Whisper Dictation");
        if attempt == 5 {
            error!("Whisper Dictation exceeded max watchdog restarts");
            break;
        }
        thread::sleep(Duration::from_millis(250 * (attempt + 1)));
    }
}

fn run_dictation_loop(
    cfg: WhisperConfig,
    rx: Receiver<DictMsg>,
    tx: Sender<DictOut>,
    loaded_flag: Arc<AtomicBool>,
) {
    let mut engine = WhisperDictationEngine::new(cfg);
    while let Ok(msg) = rx.recv() {
        match msg {
            DictMsg::Utterance {
                pcm,
                lang,
                for_command_fallback,
            } => {
                let res = engine.transcribe(&pcm, lang);
                loaded_flag.store(engine.is_loaded(), Ordering::Release);
                match res {
                    Ok(res) if !res.filtered_out && !res.text.is_empty() => {
                        let _ = tx.send(DictOut::Result {
                            text: res.text,
                            for_command_fallback,
                        });
                    }
                    Ok(_) => {
                        if for_command_fallback {
                            let _ = tx.send(DictOut::Result {
                                text: String::new(),
                                for_command_fallback: true,
                            });
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(DictOut::Error(err.to_string()));
                    }
                }
            }
            DictMsg::UpdateConfig(new_cfg) => {
                info!(
                    model = %new_cfg.model_path.display(),
                    "Updated Whisper/PhoWhisper runtime config"
                );
                engine.update_config(new_cfg);
                loaded_flag.store(engine.is_loaded(), Ordering::Release);
            }
            DictMsg::CheckIdle => {
                engine.maybe_unload_idle();
                loaded_flag.store(engine.is_loaded(), Ordering::Release);
            }
            DictMsg::Shutdown => {
                engine.unload();
                loaded_flag.store(false, Ordering::Release);
                break;
            }
        }
    }
}

fn run_exec_watchdog(
    cfg: ExecutorConfig,
    rx: Receiver<ExecMsg>,
    tx: Sender<Result<ExecOutcome, String>>,
    ui: UiOverlayHandle,
    ui_lang: Lang,
) {
    for attempt in 0..=5 {
        let cfg_c = cfg.clone();
        let rx_c = rx.clone();
        let tx_c = tx.clone();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            run_exec_loop(cfg_c, rx_c, tx_c);
        }));
        if res.is_ok() {
            break;
        }
        notify_component_restart(&ui, ui_lang, "Input Executor");
        if attempt == 5 {
            error!("Input Executor exceeded max watchdog restarts");
            break;
        }
        thread::sleep(Duration::from_millis(250 * (attempt + 1)));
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

/// Tính nhanh mức RMS chuẩn hóa `0.0..=1.0` từ khung PCM 16-bit (dùng cho sóng âm Dynamic Island).
fn compute_pcm_rms_i16(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sum_sq: f64 = 0.0;
    for &s in samples {
        let v = f64::from(s) / 32768.0;
        sum_sq += v * v;
    }
    (sum_sq / samples.len() as f64).sqrt().clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_plan_merges_colocated_move_and_click_into_clean_waypoints() {
        let seq = Action::Sequence {
            steps: vec![
                Action::Move {
                    x: 300,
                    y: 400,
                    relative: false,
                },
                Action::Click {
                    button: MouseButton::Left,
                    count: 1,
                },
                Action::Move {
                    x: 200,
                    y: -50,
                    relative: true,
                },
                Action::Click {
                    button: MouseButton::Left,
                    count: 2,
                },
            ],
        };
        let (plan, impact, _, delay) = build_plan_for_action(seq, (100, 100), true, 350);
        assert_eq!(plan.origin, (100, 100));
        assert_eq!(plan.waypoints.len(), 2);
        assert_eq!((plan.waypoints[0].x, plan.waypoints[0].y), (300, 400));
        assert_eq!(plan.waypoints[0].kind, AgentStepKind::Click);
        assert_eq!((plan.waypoints[1].x, plan.waypoints[1].y), (500, 350));
        assert_eq!(plan.waypoints[1].kind, AgentStepKind::DoubleClick);
        assert_eq!((impact.x, impact.y), (500, 350));
        assert_eq!(delay, 350);
    }
}
