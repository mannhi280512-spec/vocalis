//! Client IPC Named Pipe đồng bộ kết nối tới `vocalis.exe` (`\\.\pipe\vocalis-<user-sid>`).
//! Tự động kết nối lại khi engine chưa sẵn sàng; phát sự kiện đẩy (`MicLevel`, `LearnResult`, `SettingsNav`).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use core_common::{
    IpcCommand, IpcEvent, IpcRequest, IpcResponse, IpcServerMessage, pipe_path_for_sid,
};
use crossbeam_channel::{Receiver, Sender, bounded};
use eframe::egui;
use tracing::{debug, warn};

/// Sự kiện chuyển từ thread IPC lên UI thread `eframe`.
#[derive(Debug, Clone)]
pub enum IpcUiMsg {
    Connected(bool),
    Event(IpcEvent),
    Response(IpcResponse),
}

pub struct IpcClient {
    out_tx: Sender<IpcRequest>,
    pub ui_rx: Receiver<IpcUiMsg>,
    connected: Arc<AtomicBool>,
    next_id: AtomicU64,
    shutdown: Arc<AtomicBool>,
}

impl IpcClient {
    #[must_use]
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (out_tx, out_rx) = bounded::<IpcRequest>(64);
        let (ui_tx, ui_rx) = bounded::<IpcUiMsg>(256);
        let connected = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));

        let sid = current_user_sid();
        let pipe_path = pipe_path_for_sid(&sid);

        let conn_flag = Arc::clone(&connected);
        let stop_flag = Arc::clone(&shutdown);

        let _ = thread::Builder::new()
            .name("vocalis-settings-ipc".to_string())
            .spawn(move || {
                run_client_loop(pipe_path, out_rx, ui_tx, conn_flag, stop_flag, egui_ctx);
            });

        Self {
            out_tx,
            ui_rx,
            connected,
            next_id: AtomicU64::new(1),
            shutdown,
        }
    }

    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Gửi lệnh IPC bất đồng bộ; câu trả lời sẽ về qua `ui_rx` dưới dạng `IpcUiMsg::Response`.
    pub fn send(&self, cmd: IpcCommand) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = IpcRequest { id, cmd };
        let _ = self.out_tx.try_send(req);
        id
    }
}

impl Drop for IpcClient {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn run_client_loop(
    pipe_path: String,
    out_rx: Receiver<IpcRequest>,
    ui_tx: Sender<IpcUiMsg>,
    connected: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    egui_ctx: egui::Context,
) {
    #[cfg(windows)]
    {
        use interprocess::ConnectWaitMode;
        use interprocess::os::windows::named_pipe::{DuplexPipeStream, pipe_mode};

        while !shutdown.load(Ordering::Acquire) {
            let stream = match DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path_with_wait_mode(
                pipe_path.as_str(),
                ConnectWaitMode::Timeout(Duration::from_millis(800)),
            ) {
                Ok(s) => s,
                Err(_) => {
                    if connected.swap(false, Ordering::AcqRel) {
                        let _ = ui_tx.try_send(IpcUiMsg::Connected(false));
                        egui_ctx.request_repaint();
                    }
                    // Dọn hàng đợi cũ để tránh dồn request khi mất kết nối.
                    while out_rx.try_recv().is_ok() {}
                    thread::sleep(Duration::from_millis(700));
                    continue;
                }
            };

            debug!(pipe = %pipe_path, "Connected to Vocalis engine IPC");
            connected.store(true, Ordering::Release);
            let _ = ui_tx.try_send(IpcUiMsg::Connected(true));
            egui_ctx.request_repaint();

            let (recv_half, mut send_half) = stream.split();
            let alive = Arc::new(AtomicBool::new(true));
            let alive_r = Arc::clone(&alive);
            let ui_tx_r = ui_tx.clone();
            let ctx_r = egui_ctx.clone();

            // Thread đọc response & push event từ engine.
            let reader_join = thread::Builder::new()
                .name("vocalis-settings-ipc-r".to_string())
                .spawn(move || {
                    let mut reader = BufReader::new(recv_half);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) => break,
                            Ok(_) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }
                                match serde_json::from_str::<IpcServerMessage>(trimmed) {
                                    Ok(IpcServerMessage::Response(resp)) => {
                                        let _ = ui_tx_r.try_send(IpcUiMsg::Response(resp));
                                        ctx_r.request_repaint();
                                    }
                                    Ok(IpcServerMessage::Event(ev)) => {
                                        let _ = ui_tx_r.try_send(IpcUiMsg::Event(ev));
                                        ctx_r.request_repaint();
                                    }
                                    Err(err) => {
                                        warn!(error = %err, "Failed to parse IPC server message");
                                    }
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    alive_r.store(false, Ordering::Release);
                });

            // Vòng lặp ghi request sang engine.
            while alive.load(Ordering::Acquire) && !shutdown.load(Ordering::Acquire) {
                match out_rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(req) => {
                        if let Ok(mut line) = serde_json::to_string(&req) {
                            line.push('\n');
                            if send_half.write_all(line.as_bytes()).is_err()
                                || send_half.flush().is_err()
                            {
                                break;
                            }
                        }
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                }
            }

            drop(send_half);
            if let Ok(j) = reader_join {
                let _ = j.join();
            }

            connected.store(false, Ordering::Release);
            let _ = ui_tx.try_send(IpcUiMsg::Connected(false));
            egui_ctx.request_repaint();
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (pipe_path, out_rx, ui_tx, connected, shutdown, egui_ctx);
    }
}

/// Hàng đợi ánh xạ `request_id -> tag` giúp UI biết response trả về thuộc hành động nào.
#[derive(Default)]
pub struct PendingRequests {
    map: Mutex<HashMap<u64, &'static str>>,
}

impl PendingRequests {
    pub fn track(&self, id: u64, tag: &'static str) {
        if let Ok(mut m) = self.map.lock() {
            m.insert(id, tag);
        }
    }

    pub fn take(&self, id: u64) -> Option<&'static str> {
        self.map.lock().ok()?.remove(&id)
    }
}

#[must_use]
fn current_user_sid() -> String {
    #[cfg(windows)]
    {
        win_sid::get_current_user_sid().unwrap_or_else(|| "default".to_string())
    }
    #[cfg(not(windows))]
    {
        "default".to_string()
    }
}

#[cfg(windows)]
mod win_sid {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::PWSTR;

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: Đóng token handle tiến trình hiện tại.
                let _ = unsafe { CloseHandle(self.0) };
            }
        }
    }

    struct LocalFreeGuard(*mut c_void);
    impl Drop for LocalFreeGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Giải phóng chuỗi SID do `ConvertSidToStringSidW` cấp phát.
                let _ = unsafe { LocalFree(Some(HLOCAL(self.0))) };
            }
        }
    }

    pub fn get_current_user_sid() -> Option<String> {
        let mut token = HANDLE::default();
        // SAFETY: Truy vấn token của chính `vocalis-settings.exe`.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
        let _tok = OwnedHandle(token);

        let mut needed: u32 = 0;
        // SAFETY: Lấy kích thước buffer cho `TokenUser`.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        // SAFETY: Đọc `TOKEN_USER` vào buffer đúng kích thước.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr().cast()),
                needed,
                &mut needed,
            )
        }
        .ok()?;
        // SAFETY: Buffer chứa `TOKEN_USER` hợp lệ.
        let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
        let mut sid_str = PWSTR::null();
        // SAFETY: Chuyển SID sang chuỗi UTF-16; giải phóng bởi `LocalFreeGuard`.
        unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_str) }.ok()?;
        let _free = LocalFreeGuard(sid_str.0.cast());
        // SAFETY: Chuỗi UTF-16 kết thúc bằng NUL.
        unsafe { sid_str.to_string().ok() }
    }
}
