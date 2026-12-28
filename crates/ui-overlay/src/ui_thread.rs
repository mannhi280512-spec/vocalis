//! Win32 UI thread duy nhất sở hữu Status Bar, Mouse Grid, Beeper, TTS và message-only window điều phối.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use core_common::{BeepKind, Lang, MicStatus, ModeSummary};
use crossbeam_channel::{Sender, bounded};

use crate::error::UiError;
use crate::grid::render::GridRenderData;
use crate::status_bar::{OverlayPosition, StatusBarState};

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
    MoveStatusBar(OverlayPosition),
    ShowGrid {
        data: GridRenderData,
        requested_at: Instant,
    },
    HideGrid,
    PlayBeep(BeepKind),
    Speak {
        text: String,
        lang: Lang,
    },
    UpdateFeedback {
        beep: bool,
        tts: bool,
        volume: f32,
    },
    UpdateOverlayStyle {
        position: OverlayPosition,
        scale: f32,
        high_contrast: bool,
        follow_system_hc: bool,
    },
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
                // SAFETY: `raw` là HWND message-only window sống suốt vòng đời UI thread;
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
    pub fn spawn(
        initial_status: StatusBarState,
        beep_enabled: bool,
        tts_enabled: bool,
        feedback_volume: f32,
        event_tx: Sender<UiEvent>,
    ) -> Result<Self, UiError> {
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
                win_ui::run_ui_thread(
                    initial_status,
                    beep_enabled,
                    tts_enabled,
                    feedback_volume,
                    cmd_rx,
                    event_tx,
                    hwnd_slot,
                    ready_tx,
                );
                #[cfg(not(windows))]
                {
                    let _ = (
                        initial_status,
                        beep_enabled,
                        tts_enabled,
                        feedback_volume,
                        cmd_rx,
                        event_tx,
                        hwnd_slot,
                    );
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

    use crossbeam_channel::{Receiver, Sender};
    use tracing::{debug, error, info};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW,
        GetWindowLongPtrW, HWND_MESSAGE, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
        PostQuitMessage, RegisterClassExW, SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY, WM_POWERBROADCAST,
        WM_WTSSESSION_CHANGE, WNDCLASSEXW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };
    use windows::core::w;

    use super::{SelfTestReport, UiCmd, UiEvent, WM_APP_WAKE};
    use crate::dpi::current_gdi_object_count;
    use crate::feedback::{Beeper, TtsEngine};
    use crate::grid::render::{GridOverlayWindow, GridRenderData};
    use crate::grid::{GridMode, GridModel};
    use crate::monitors::{enum_monitors, monitor_for_cursor};
    use crate::raii::{ComStaGuard, OwnedHwnd};
    use crate::status_bar::{StatusBarState, StatusBarWindow};

    struct CoordinatorState {
        cmd_rx: Receiver<UiCmd>,
        event_tx: Sender<UiEvent>,
        status_bar: StatusBarWindow,
        grid: GridOverlayWindow,
        beeper: Beeper,
        tts: TtsEngine,
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_ui_thread(
        initial_status: StatusBarState,
        beep_enabled: bool,
        tts_enabled: bool,
        feedback_volume: f32,
        cmd_rx: Receiver<UiCmd>,
        event_tx: Sender<UiEvent>,
        hwnd_slot: Arc<AtomicIsize>,
        ready_tx: Sender<Result<isize, String>>,
    ) {
        let _com = ComStaGuard::init();

        let monitors = enum_monitors();
        let primary = monitor_for_cursor(&monitors);

        let status_bar = match StatusBarWindow::create(initial_status, primary) {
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

        let beeper = Beeper::new(beep_enabled, feedback_volume);
        let tts = TtsEngine::new(tts_enabled, feedback_volume);

        // Tạo cửa sổ điều phối message-only nhận WM_APP_WAKE, WM_DISPLAYCHANGE, WM_POWERBROADCAST, WTS session.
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

        // SAFETY: Tạo cửa sổ ẩn (không phải HWND_MESSAGE để vẫn nhận được broadcast WM_DISPLAYCHANGE / WM_POWERBROADCAST).
        let hwnd = match unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Vocalis Coordinator"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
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

        let state = Box::new(CoordinatorState {
            cmd_rx,
            event_tx,
            status_bar,
            grid,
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
        let result = catch_unwind(|| match msg {
            WM_APP_WAKE => {
                // SAFETY: Xử lý toàn bộ lệnh chờ trên UI thread.
                unsafe { drain_commands(hwnd) };
                LRESULT(0)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                // SAFETY: Cập nhật hình học Status Bar khi đổi màn hình / DPI.
                unsafe {
                    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CoordinatorState;
                    if !ptr.is_null() {
                        let st = &mut *ptr;
                        let monitors = enum_monitors();
                        let mon = monitor_for_cursor(&monitors);
                        st.status_bar.set_monitor(mon);
                        let _ = st.event_tx.try_send(UiEvent::DisplayChanged);
                    }
                }
                LRESULT(0)
            }
            WM_POWERBROADCAST => {
                let ev = wparam.0 as u32;
                if ev == PBT_APMRESUMEAUTOMATIC || ev == PBT_APMRESUMESUSPEND {
                    // SAFETY: Thông báo máy vừa thức giấc từ Sleep để khởi động lại audio pipeline.
                    unsafe {
                        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CoordinatorState;
                        if !ptr.is_null() {
                            let _ = (*ptr).event_tx.try_send(UiEvent::PowerResumed);
                        }
                    }
                }
                LRESULT(1)
            }
            WM_WTSSESSION_CHANGE => {
                let code = wparam.0 as u32;
                if code == WTS_SESSION_LOCK || code == WTS_SESSION_UNLOCK {
                    let locked = code == WTS_SESSION_LOCK;
                    // SAFETY: Thông báo khóa/mở khóa phiên tới Router.
                    unsafe {
                        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CoordinatorState;
                        if !ptr.is_null() {
                            let _ = (*ptr).event_tx.try_send(UiEvent::SessionLocked(locked));
                        }
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: Giải phóng `CoordinatorState` đúng một lần khi cửa sổ coordinator bị hủy.
                unsafe {
                    let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut CoordinatorState;
                    if !ptr.is_null() {
                        drop(Box::from_raw(ptr));
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            // SAFETY: Mặc định về `DefWindowProcW`.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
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
                    st.status_bar.update(
                        |s| {
                            s.mode = mode;
                            s.lang = lang;
                            s.partial.clear();
                        },
                        false,
                    );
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
                    st.status_bar.update(|s| s.mic_status = status, false);
                }
                UiCmd::MoveStatusBar(pos) => {
                    st.status_bar.update(|s| s.position = pos, false);
                }
                UiCmd::ShowGrid { data, requested_at } => {
                    st.grid.show(data);
                    let show_ms = requested_at.elapsed().as_secs_f64() * 1000.0;
                    debug!(show_ms = format!("{show_ms:.2}"), "Mouse Grid rendered");
                }
                UiCmd::HideGrid => {
                    st.grid.hide();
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
                        // Thiếu giọng vi-VN hoặc TTS tắt -> tự fallback beep.
                        let dur = st.beeper.play(core_common::BeepKind::Unknown);
                        if dur > 0 {
                            let _ = st.event_tx.try_send(UiEvent::FeedbackMutedForMs(dur));
                        }
                    }
                }
                UiCmd::UpdateFeedback { beep, tts, volume } => {
                    st.beeper.update(beep, volume);
                    st.tts.update(tts, volume);
                }
                UiCmd::UpdateOverlayStyle {
                    position,
                    scale,
                    high_contrast,
                    follow_system_hc,
                } => {
                    st.status_bar.update(
                        |s| {
                            s.position = position;
                            s.scale = scale;
                            s.high_contrast = high_contrast;
                            s.follow_system_hc = follow_system_hc;
                        },
                        false,
                    );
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

                    // Làm ấm 1 lần trước khi đo baseline GDI (tạo cache ban đầu của Windows nếu có).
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
                    // SAFETY: Kết thúc vòng lặp `GetMessageW` sạch sẽ trên UI thread.
                    unsafe { PostQuitMessage(0) };
                    return;
                }
            }
        }
    }
}
