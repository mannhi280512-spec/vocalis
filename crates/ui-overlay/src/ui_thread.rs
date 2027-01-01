//! Win32 UI thread duy nhất sở hữu Status Bar, Mouse Grid, System Tray, Beeper, TTS
//! và cửa sổ điều phối ẩn nhận broadcast (`WM_DISPLAYCHANGE`, `WM_POWERBROADCAST`, `TaskbarCreated`, `WM_HOTKEY`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use core_common::{BeepKind, Lang, MicStatus, ModeSummary};
use crossbeam_channel::{Sender, bounded};

use crate::agent_fx::{AgentEffectStyle, AgentImpactEvent, AgentPlanPreview};
use crate::error::UiError;
use crate::grid::render::GridRenderData;
use crate::status_bar::{OverlayPosition, OverlayTheme, StatusBarState};
use crate::tray::TrayAction;

/// Tùy chọn khởi tạo UI thread.
#[derive(Debug, Clone)]
pub struct UiSpawnOptions {
    pub initial_status: StatusBarState,
    pub agent_fx_style: AgentEffectStyle,
    pub beep_enabled: bool,
    pub tts_enabled: bool,
    pub feedback_volume: f32,
    pub enable_tray: bool,
    pub caretaker_hotkey: String,
}

/// Lệnh từ Router gửi tới Win32 UI thread.
#[derive(Debug, Clone)]
pub enum UiCmd {
    SetMode {
        mode: ModeSummary,
        lang: Lang,
    },
    SetPartial(String),
    SetLastCommand(String),
    SetMicStatus(MicStatus),
    /// Cập nhật biên độ micro (RMS 0.0..=1.0) & trạng thái đang nói (~25 Hz khi đang nghe) cho Dynamic Island.
    SetAudioActivity {
        rms: f32,
        speaking: bool,
    },
    MoveStatusBar(OverlayPosition),
    ShowGrid {
        data: GridRenderData,
        requested_at: Instant,
    },
    HideGrid,
    /// Hiển thị gợi ý đường đi, vòng ngắm mục tiêu, nhãn nổi & hào quang Agent trước khi thực thi.
    PreviewAgentPlan(AgentPlanPreview),
    /// Phát sóng lan tỏa & nhấn sáng hào quang tại điểm Agent vừa thực thi.
    TriggerAgentImpact(AgentImpactEvent),
    /// Xóa ngay toàn bộ hiệu ứng gợi ý đường đi & hào quang Agent (khi hủy/dừng/tạm dừng).
    ClearAgentEffects,
    /// Cập nhật cấu hình lớp hiệu ứng Agent (hot-reload từ Settings).
    UpdateAgentEffectStyle(AgentEffectStyle),
    PlayBeep(BeepKind),
    Speak {
        text: String,
        lang: Lang,
    },
    ShowTrayBalloon {
        title: String,
        message: String,
    },
    UpdateFeedback {
        beep: bool,
        tts: bool,
        volume: f32,
    },
    UpdateOverlayStyle {
        position: OverlayPosition,
        scale: f32,
        theme: OverlayTheme,
        high_contrast: bool,
        follow_system_hc: bool,
    },
    UpdateCaretakerHotkey(String),
    /// Chạy kiểm thử tự động mở/đóng Mouse Grid `cycles` lần trên UI thread để đo rò rỉ GDI & độ trễ.
    RunSelfTest {
        cycles: u32,
        reply: Sender<SelfTestReport>,
    },
    Quit,
}

/// Sự kiện từ Win32 UI thread gửi ngược về Router.
#[derive(Debug, Clone)]
pub enum UiEvent {
    TrayAction(TrayAction),
    CaretakerHotkeyPressed,
    DisplayChanged,
    PowerResumed,
    SessionLocked(bool),
    FeedbackMutedForMs(u64),
}

/// Báo cáo kiểm thử tự động (`--selftest`) cho Phase 3 AC.
#[derive(Debug, Clone)]
pub struct SelfTestReport {
    pub cycles: u32,
    pub gdi_before: u32,
    pub gdi_after: u32,
    pub first_show_ms: f64,
    pub max_show_ms: f64,
}

/// Handle thread-safe gửi lệnh tới Win32 UI thread qua channel + `PostMessageW(WM_APP_WAKE)`.
#[derive(Clone)]
pub struct UiOverlayHandle {
    cmd_tx: Sender<UiCmd>,
    msg_hwnd_raw: Arc<std::sync::atomic::AtomicIsize>,
    alive: Arc<AtomicBool>,
}

impl UiOverlayHandle {
    pub fn send(&self, cmd: UiCmd) -> Result<(), UiError> {
        if !self.alive.load(Ordering::Acquire) {
            return Err(UiError::ChannelClosed);
        }
        self.cmd_tx.send(cmd).map_err(|_| UiError::ChannelClosed)?;
        self.wake_ui_thread();
        Ok(())
    }

    pub fn try_send(&self, cmd: UiCmd) {
        if self.alive.load(Ordering::Acquire) && self.cmd_tx.try_send(cmd).is_ok() {
            self.wake_ui_thread();
        }
    }

    fn wake_ui_thread(&self) {
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

            let raw = self.msg_hwnd_raw.load(Ordering::Acquire);
            if raw != 0 {
                // SAFETY: `raw` là HWND cửa sổ điều phối sống suốt vòng đời UI thread;
                // `PostMessageW` là hàm an toàn đa luồng của Win32.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw as *mut c_void)),
                        WM_APP_WAKE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }
}

/// Quản lý vòng đời của Win32 UI thread.
pub struct UiRuntime {
    handle: UiOverlayHandle,
    join: Option<JoinHandle<()>>,
}

impl UiRuntime {
    pub fn spawn(opts: UiSpawnOptions, event_tx: Sender<UiEvent>) -> Result<Self, UiError> {
        let (cmd_tx, cmd_rx) = bounded::<UiCmd>(128);
        let (ready_tx, ready_rx) = bounded::<Result<isize, String>>(1);
        let msg_hwnd_raw = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let alive = Arc::new(AtomicBool::new(true));

        let hwnd_slot = Arc::clone(&msg_hwnd_raw);
        let alive_flag = Arc::clone(&alive);

        let join = thread::Builder::new()
            .name("vocalis-ui-win32".to_string())
            .spawn(move || {
                #[cfg(windows)]
                win_ui::run_ui_thread(opts, cmd_rx, event_tx, hwnd_slot, ready_tx);
                #[cfg(not(windows))]
                {
                    let _ = (opts, cmd_rx, event_tx, hwnd_slot);
                    let _ = ready_tx.send(Ok(0));
                }
                alive_flag.store(false, Ordering::Release);
            })
            .map_err(|e| UiError::ThreadSpawn(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(_)) => Ok(Self {
                handle: UiOverlayHandle {
                    cmd_tx,
                    msg_hwnd_raw,
                    alive,
                },
                join: Some(join),
            }),
            Ok(Err(err)) => Err(UiError::WindowCreate(err)),
            Err(_) => Err(UiError::ThreadSpawn(
                "UI thread exited before ready".to_string(),
            )),
        }
    }

    #[must_use]
    pub fn handle(&self) -> UiOverlayHandle {
        self.handle.clone()
    }

    pub fn stop(mut self) {
        let _ = self.handle.send(UiCmd::Quit);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for UiRuntime {
    fn drop(&mut self) {
        let _ = self.handle.send(UiCmd::Quit);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(windows)]
const WM_APP_WAKE: u32 = 0x8000 + 1;

#[cfg(windows)]
mod win_ui {
    use std::mem::size_of;
    use std::panic::catch_unwind;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::time::Instant;

    use core_common::{Lang, MicStatus, ModeSummary};
    use crossbeam_channel::{Receiver, Sender};
    use tracing::{debug, error, info};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW,
        GetWindowLongPtrW, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PostQuitMessage,
        RegisterClassExW, RegisterWindowMessageW, SetWindowLongPtrW, TranslateMessage,
        WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NCDESTROY,
        WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_WTSSESSION_CHANGE,
        WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_OVERLAPPED, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };
    use windows::core::w;

    use super::{SelfTestReport, UiCmd, UiEvent, UiSpawnOptions, WM_APP_WAKE};
    use crate::agent_fx::{
        AgentFxWindow, AgentImpactEvent, AgentPlanPreview, AgentStepKind, AgentWaypoint,
    };
    use crate::dpi::current_gdi_object_count;
    use crate::feedback::{Beeper, TtsEngine};
    use crate::grid::render::{GridOverlayWindow, GridRenderData};
    use crate::grid::{GridMode, GridModel};
    use crate::monitors::{enum_monitors, monitor_for_cursor};
    use crate::raii::{ComStaGuard, OwnedHwnd};
    use crate::status_bar::StatusBarWindow;
    use crate::tray::{
        CARETAKER_HOTKEY_ID, TrayAction, TrayController, WM_APP_TRAY, register_caretaker_hotkey,
        unregister_caretaker_hotkey,
    };

    struct CoordinatorState {
        cmd_rx: Receiver<UiCmd>,
        event_tx: Sender<UiEvent>,
        status_bar: StatusBarWindow,
        grid: GridOverlayWindow,
        agent_fx: AgentFxWindow,
        tray: Option<TrayController>,
        taskbar_created_msg: u32,
        current_mode: ModeSummary,
        current_lang: Lang,
        current_mic: MicStatus,
        beeper: Beeper,
        tts: TtsEngine,
    }

    pub fn run_ui_thread(
        opts: UiSpawnOptions,
        cmd_rx: Receiver<UiCmd>,
        event_tx: Sender<UiEvent>,
        hwnd_slot: Arc<AtomicIsize>,
        ready_tx: Sender<Result<isize, String>>,
    ) {
        let _com = ComStaGuard::init();

        let monitors = enum_monitors();
        let primary = monitors
            .iter()
            .find(|m| m.is_primary)
            .copied()
            .unwrap_or_else(|| monitor_for_cursor(&monitors));
        let init_mode = opts.initial_status.mode;
        let init_lang = opts.initial_status.lang;
        let init_mic = opts.initial_status.mic_status.clone();

        let status_bar = match StatusBarWindow::create(opts.initial_status, primary) {
            Ok(w) => w,
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
        };
        let grid = match GridOverlayWindow::create() {
            Ok(g) => g,
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
        };
        let agent_fx = match AgentFxWindow::create(opts.agent_fx_style) {
            Ok(fx) => fx,
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
        };

        let beeper = Beeper::new(opts.beep_enabled, opts.feedback_volume);
        let tts = TtsEngine::new(opts.tts_enabled, opts.feedback_volume);

        // Cửa sổ top-level ẩn (không phải HWND_MESSAGE) để nhận đủ broadcast:
        // TaskbarCreated (Explorer restart), WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_HOTKEY.
        let class_name = w!("VocalisUiCoordinatorClass");
        let Ok(hinst) = (unsafe { GetModuleHandleW(None) }) else {
            let _ = ready_tx.send(Err("GetModuleHandleW failed".to_string()));
            return;
        };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(coord_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: Đăng ký lớp cửa sổ coordinator.
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        // SAFETY: Tạo cửa sổ ẩn top-level (không ShowWindow); `OwnedHwnd` tự `DestroyWindow`.
        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name,
                w!("Vocalis Coordinator"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            )
        } {
            Ok(h) => OwnedHwnd(h),
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
        };

        // SAFETY: Đăng ký message chuẩn `TaskbarCreated` để khôi phục tray icon khi Explorer restart.
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

        let tray = if opts.enable_tray {
            Some(TrayController::create(
                hwnd.hwnd(),
                init_mode,
                init_lang,
                init_mic.clone(),
            ))
        } else {
            None
        };

        if !opts.caretaker_hotkey.trim().is_empty() {
            register_caretaker_hotkey(hwnd.hwnd(), &opts.caretaker_hotkey);
        }

        let state = Box::new(CoordinatorState {
            cmd_rx,
            event_tx,
            status_bar,
            grid,
            agent_fx,
            tray,
            taskbar_created_msg,
            current_mode: init_mode,
            current_lang: init_lang,
            current_mic: init_mic,
            beeper,
            tts,
        });
        // SAFETY: Gắn state vào `GWLP_USERDATA`; giải phóng tại `WM_NCDESTROY`.
        unsafe {
            SetWindowLongPtrW(hwnd.hwnd(), GWLP_USERDATA, Box::into_raw(state) as isize);
            let _ = WTSRegisterSessionNotification(hwnd.hwnd(), NOTIFY_FOR_THIS_SESSION);
        }

        let raw = hwnd.hwnd().0 as isize;
        hwnd_slot.store(raw, Ordering::Release);
        let _ = ready_tx.send(Ok(raw));

        // Vòng lặp GetMessageW chuẩn Win32 (không busy-wait).
        let mut msg = MSG::default();
        // SAFETY: Vòng lặp message chuẩn trên UI thread.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            unregister_caretaker_hotkey(hwnd.hwnd());
            let _ = WTSUnRegisterSessionNotification(hwnd.hwnd());
        }

        hwnd_slot.store(0, Ordering::Release);
        drop(hwnd);
        info!("Win32 UI thread exited cleanly");
    }

    unsafe extern "system" fn coord_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let result = catch_unwind(|| {
            // Kiểm tra broadcast `TaskbarCreated` trước (ID động do OS cấp).
            // SAFETY: Đọc `GWLP_USERDATA` gắn trên chính `hwnd` này.
            let state_ptr =
                unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut CoordinatorState;
            if !state_ptr.is_null() {
                // SAFETY: `state_ptr` sống đến `WM_NCDESTROY` trên chính UI thread này.
                let st = unsafe { &mut *state_ptr };
                if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
                    if let Some(ref mut tray) = st.tray {
                        tray.on_taskbar_created();
                    }
                    return LRESULT(0);
                }
            }

            match msg {
                WM_APP_WAKE => {
                    // SAFETY: Xử lý toàn bộ lệnh chờ trên UI thread.
                    unsafe { drain_commands(hwnd) };
                    LRESULT(0)
                }
                WM_APP_TRAY => {
                    let event_code = (lparam.0 as u32) & 0xFFFF;
                    if !state_ptr.is_null() {
                        // SAFETY: `state_ptr` hợp lệ trên UI thread.
                        let st = unsafe { &mut *state_ptr };
                        if event_code == WM_RBUTTONUP || event_code == WM_CONTEXTMENU {
                            if let Some(ref tray) = st.tray
                                && let Some(action) = tray.show_context_menu()
                            {
                                let _ = st.event_tx.try_send(UiEvent::TrayAction(action));
                            }
                        } else if event_code == WM_LBUTTONDBLCLK {
                            let _ = st
                                .event_tx
                                .try_send(UiEvent::TrayAction(TrayAction::OpenSettings));
                        }
                    }
                    LRESULT(0)
                }
                WM_HOTKEY => {
                    if wparam.0 as i32 == CARETAKER_HOTKEY_ID && !state_ptr.is_null() {
                        // SAFETY: `state_ptr` hợp lệ trên UI thread.
                        let st = unsafe { &mut *state_ptr };
                        let _ = st.event_tx.try_send(UiEvent::CaretakerHotkeyPressed);
                    }
                    LRESULT(0)
                }
                WM_DISPLAYCHANGE | WM_DPICHANGED => {
                    if !state_ptr.is_null() {
                        // SAFETY: Cập nhật hình học Status Bar trên màn hình chính khi đổi màn hình / DPI.
                        let st = unsafe { &mut *state_ptr };
                        let monitors = enum_monitors();
                        let mon = monitors
                            .iter()
                            .find(|m| m.is_primary)
                            .copied()
                            .unwrap_or_else(|| monitor_for_cursor(&monitors));
                        st.status_bar.set_monitor(mon);
                        let _ = st.event_tx.try_send(UiEvent::DisplayChanged);
                    }
                    LRESULT(0)
                }
                WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                    if !state_ptr.is_null() {
                        // SAFETY: Vẽ lại Status Bar & Agent FX ngay khi Windows bật/tắt High Contrast hệ thống.
                        let st = unsafe { &mut *state_ptr };
                        st.status_bar.refresh();
                        st.agent_fx.refresh();
                    }
                    LRESULT(0)
                }
                WM_POWERBROADCAST => {
                    let ev = wparam.0 as u32;
                    if (ev == PBT_APMRESUMEAUTOMATIC || ev == PBT_APMRESUMESUSPEND)
                        && !state_ptr.is_null()
                    {
                        // SAFETY: Thông báo máy vừa thức giấc từ Sleep để khởi động lại audio pipeline.
                        let st = unsafe { &mut *state_ptr };
                        let _ = st.event_tx.try_send(UiEvent::PowerResumed);
                    }
                    LRESULT(1)
                }
                WM_WTSSESSION_CHANGE => {
                    let code = wparam.0 as u32;
                    if (code == WTS_SESSION_LOCK || code == WTS_SESSION_UNLOCK)
                        && !state_ptr.is_null()
                    {
                        let locked = code == WTS_SESSION_LOCK;
                        // SAFETY: Thông báo khóa/mở khóa phiên tới Router.
                        let st = unsafe { &mut *state_ptr };
                        let _ = st.event_tx.try_send(UiEvent::SessionLocked(locked));
                    }
                    LRESULT(0)
                }
                WM_NCDESTROY => {
                    // SAFETY: Giải phóng `CoordinatorState` (bao gồm `TrayController` → `NIM_DELETE`)
                    // đúng một lần khi cửa sổ coordinator bị hủy.
                    unsafe {
                        let ptr =
                            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut CoordinatorState;
                        if !ptr.is_null() {
                            drop(Box::from_raw(ptr));
                        }
                        DefWindowProcW(hwnd, msg, wparam, lparam)
                    }
                }
                // SAFETY: Mặc định về `DefWindowProcW`.
                _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        });

        match result {
            Ok(res) => res,
            Err(_) => {
                error!("Panic caught inside coord_wnd_proc");
                // SAFETY: Fallback an toàn.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn drain_commands(hwnd: HWND) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut CoordinatorState;
        if ptr.is_null() {
            return;
        }
        let st = unsafe { &mut *ptr };

        while let Ok(cmd) = st.cmd_rx.try_recv() {
            match cmd {
                UiCmd::SetMode { mode, lang } => {
                    st.current_mode = mode;
                    st.current_lang = lang;
                    st.status_bar.update(
                        |s| {
                            s.mode = mode;
                            s.lang = lang;
                            s.partial.clear();
                        },
                        false,
                    );
                    if let Some(ref mut tray) = st.tray {
                        tray.update_state(st.current_mode, st.current_lang, st.current_mic.clone());
                    }
                }
                UiCmd::SetPartial(text) => {
                    st.status_bar.update(|s| s.partial = text, false);
                }
                UiCmd::SetLastCommand(text) => {
                    st.status_bar.update(
                        |s| {
                            s.partial.clear();
                            s.last_command = text;
                        },
                        true,
                    );
                }
                UiCmd::SetMicStatus(status) => {
                    st.current_mic = status.clone();
                    st.status_bar.update(|s| s.mic_status = status, false);
                    if let Some(ref mut tray) = st.tray {
                        tray.update_state(st.current_mode, st.current_lang, st.current_mic.clone());
                    }
                }
                UiCmd::SetAudioActivity { rms, speaking } => {
                    st.status_bar.set_audio_activity(rms, speaking);
                }
                UiCmd::MoveStatusBar(pos) => {
                    st.status_bar.update(|s| s.position = pos, false);
                }
                UiCmd::ShowGrid { data, requested_at } => {
                    st.status_bar.wake_activity();
                    st.grid.show(data);
                    let show_ms = requested_at.elapsed().as_secs_f64() * 1000.0;
                    debug!(show_ms = format!("{show_ms:.2}"), "Mouse Grid rendered");
                }
                UiCmd::HideGrid => {
                    st.grid.hide();
                }
                UiCmd::PreviewAgentPlan(plan) => {
                    let hold_ms = plan.preview_ms.saturating_add(900);
                    let island_label = if plan.waypoints.len() > 1 {
                        format!("{} ({} bước)", plan.action_title, plan.waypoints.len())
                    } else {
                        plan.action_title.clone()
                    };
                    st.status_bar
                        .set_agent_activity(true, Some(island_label), hold_ms);
                    st.agent_fx.preview_plan(plan);
                }
                UiCmd::TriggerAgentImpact(impact) => {
                    let label = (!impact.label.is_empty()).then(|| impact.label.clone());
                    st.status_bar.set_agent_activity(true, label, 750);
                    st.agent_fx.trigger_impact(impact);
                }
                UiCmd::ClearAgentEffects => {
                    st.agent_fx.clear();
                    st.status_bar.set_agent_activity(false, None, 0);
                }
                UiCmd::UpdateAgentEffectStyle(style) => {
                    st.agent_fx.update_style(style);
                }
                UiCmd::PlayBeep(kind) => {
                    let dur = st.beeper.play(kind);
                    if dur > 0 {
                        let _ = st.event_tx.try_send(UiEvent::FeedbackMutedForMs(dur));
                    }
                }
                UiCmd::Speak { text, lang } => {
                    if let Some(est_ms) = st.tts.speak(&text, lang) {
                        let _ = st.event_tx.try_send(UiEvent::FeedbackMutedForMs(est_ms));
                    } else {
                        let dur = st.beeper.play(core_common::BeepKind::Unknown);
                        if dur > 0 {
                            let _ = st.event_tx.try_send(UiEvent::FeedbackMutedForMs(dur));
                        }
                    }
                }
                UiCmd::ShowTrayBalloon { title, message } => {
                    if let Some(ref tray) = st.tray {
                        tray.show_balloon(&title, &message);
                    }
                }
                UiCmd::UpdateFeedback { beep, tts, volume } => {
                    st.beeper.update(beep, volume);
                    st.tts.update(tts, volume);
                }
                UiCmd::UpdateOverlayStyle {
                    position,
                    scale,
                    theme,
                    high_contrast,
                    follow_system_hc,
                } => {
                    st.status_bar.update(
                        |s| {
                            s.position = position;
                            s.scale = scale;
                            s.theme = theme;
                            s.high_contrast = high_contrast;
                            s.follow_system_hc = follow_system_hc;
                        },
                        false,
                    );
                }
                UiCmd::UpdateCaretakerHotkey(spec) => {
                    register_caretaker_hotkey(hwnd, &spec);
                }
                UiCmd::RunSelfTest { cycles, reply } => {
                    let monitors = enum_monitors();
                    let mon = monitor_for_cursor(&monitors);
                    let model = GridModel::new(mon.rect, GridMode::Recursive3x3, 12, 8);
                    let data = GridRenderData::from_model(
                        mon,
                        &model,
                        &core_common::config::GridSettings::default(),
                        true,
                    );

                    st.grid.show(data.clone());
                    st.grid.hide();
                    let gdi_before = current_gdi_object_count();

                    let mut first_show_ms = 0.0_f64;
                    let mut max_show_ms = 0.0_f64;
                    for i in 0..cycles {
                        let t0 = Instant::now();
                        st.grid.show(data.clone());
                        let dt = t0.elapsed().as_secs_f64() * 1000.0;
                        if i == 0 {
                            first_show_ms = dt;
                        }
                        max_show_ms = max_show_ms.max(dt);
                        st.grid.hide();
                    }
                    // Kiểm tra thêm vòng đời vẽ Dynamic Island (Siri glow + sóng âm + clip region) không rò GDI.
                    st.status_bar.update(
                        |s| {
                            s.mode = ModeSummary::Dictation;
                            s.partial = "Kiểm thử Dynamic Island tiếng Việt có dấu".to_string();
                            s.speaking = true;
                            s.mic_rms = 0.45;
                        },
                        false,
                    );
                    for i in 0..20_u32 {
                        let rms = ((i % 10) as f32) / 10.0;
                        st.status_bar.set_audio_activity(rms, true);
                    }
                    st.status_bar.update(
                        |s| {
                            s.mode = ModeSummary::Sleeping;
                            s.partial.clear();
                            s.speaking = false;
                            s.mic_rms = 0.0;
                        },
                        false,
                    );

                    // Kiểm tra thêm vòng đời vẽ Agent FX Overlay (đường đi, vòng ngắm, hào quang, sóng lan tỏa) không rò GDI.
                    let cx = mon.rect.left + mon.rect.width() / 2;
                    let cy = mon.rect.top + mon.rect.height() / 2;
                    for _ in 0..8_u32 {
                        st.agent_fx.preview_plan(AgentPlanPreview {
                            origin: (cx - 180, cy - 90),
                            waypoints: vec![
                                AgentWaypoint {
                                    x: cx,
                                    y: cy,
                                    kind: AgentStepKind::Drag,
                                    label: "Bước 1".to_string(),
                                },
                                AgentWaypoint {
                                    x: cx + 180,
                                    y: cy + 80,
                                    kind: AgentStepKind::DoubleClick,
                                    label: "Bước 2".to_string(),
                                },
                            ],
                            action_title: "Kiểm thử Agent FX".to_string(),
                            preview_ms: 350,
                        });
                        st.agent_fx.trigger_impact(AgentImpactEvent {
                            x: cx + 180,
                            y: cy + 80,
                            kind: AgentStepKind::DoubleClick,
                            label: "Kiểm thử Agent FX".to_string(),
                        });
                        st.agent_fx.clear();
                    }
                    st.status_bar.set_agent_activity(false, None, 0);

                    let gdi_after = current_gdi_object_count();
                    let _ = reply.send(SelfTestReport {
                        cycles,
                        gdi_before,
                        gdi_after,
                        first_show_ms,
                        max_show_ms,
                    });
                }
                UiCmd::Quit => {
                    st.grid.hide();
                    st.agent_fx.clear();
                    // SAFETY: Kết thúc vòng lặp `GetMessageW` sạch sẽ trên UI thread.
                    unsafe { PostQuitMessage(0) };
                    return;
                }
            }
        }
    }
}
