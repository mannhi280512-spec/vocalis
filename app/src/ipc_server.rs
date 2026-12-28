//! Máy chủ IPC Named Pipe (`\\.\pipe\vocalis-<user-sid>`) với DACL giới hạn chỉ user hiện tại,
//! giao thức JSON Lines đồng bộ qua `interprocess` (không dùng async runtime — ADR-09).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use core_common::{
    IpcCommand, IpcEvent, IpcRequest, IpcResponse, IpcServerMessage, pipe_path_for_sid,
};
use crossbeam_channel::{Sender, bounded};
use tracing::{debug, info, warn};

/// Yêu cầu IPC đã giải mã chuyển lên vòng lặp Router.
pub struct IpcEnvelope {
    pub client_id: u64,
    pub req: IpcRequest,
    pub reply_tx: Sender<IpcResponse>,
}

struct ClientSlot {
    tx: Sender<IpcServerMessage>,
    mic_level_subscribed: AtomicBool,
}

/// Handle chia sẻ giữa Router và các luồng IPC để đẩy event (`MicLevel`, `LearnResult`, `SettingsNav`...).
#[derive(Clone)]
pub struct IpcBroadcaster {
    clients: Arc<Mutex<HashMap<u64, Arc<ClientSlot>>>>,
}

impl IpcBroadcaster {
    fn new() -> Self {
        Self {
            clients: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn set_mic_level_subscription(&self, client_id: u64, enabled: bool) {
        if let Ok(map) = self.clients.lock()
            && let Some(slot) = map.get(&client_id)
        {
            slot.mic_level_subscribed.store(enabled, Ordering::Release);
        }
    }

    #[must_use]
    pub fn has_mic_level_subscriber(&self) -> bool {
        if let Ok(map) = self.clients.lock() {
            map.values()
                .any(|s| s.mic_level_subscribed.load(Ordering::Acquire))
        } else {
            false
        }
    }

    pub fn broadcast_mic_level(&self, rms: f32, vad: bool) {
        let msg = IpcServerMessage::Event(IpcEvent::MicLevel { rms, vad });
        if let Ok(map) = self.clients.lock() {
            for slot in map.values() {
                if slot.mic_level_subscribed.load(Ordering::Acquire) {
                    let _ = slot.tx.try_send(msg.clone());
                }
            }
        }
    }

    pub fn broadcast_event(&self, event: IpcEvent) {
        let msg = IpcServerMessage::Event(event);
        if let Ok(map) = self.clients.lock() {
            for slot in map.values() {
                let _ = slot.tx.try_send(msg.clone());
            }
        }
    }

    #[must_use]
    pub fn connected_count(&self) -> usize {
        self.clients.lock().map(|m| m.len()).unwrap_or(0)
    }
}

/// Lấy Windows User SID dạng chuỗi (`S-1-5-21-...`) của tiến trình hiện tại.
#[must_use]
pub fn current_user_sid() -> String {
    #[cfg(windows)]
    {
        win_sid::get_current_user_sid().unwrap_or_else(|| "default".to_string())
    }
    #[cfg(not(windows))]
    {
        "default".to_string()
    }
}

/// Khởi chạy máy chủ Named Pipe trong thread nền.
pub fn start_ipc_server(
    user_sid: &str,
    req_tx: Sender<IpcEnvelope>,
) -> Result<(IpcBroadcaster, Arc<AtomicBool>), String> {
    let broadcaster = IpcBroadcaster::new();
    let shutdown = Arc::new(AtomicBool::new(false));
    let pipe_path = pipe_path_for_sid(user_sid);

    #[cfg(windows)]
    {
        use interprocess::os::windows::named_pipe::{PipeListenerOptions, pipe_mode};
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        use widestring::U16CString;

        let mut opts = PipeListenerOptions::new()
            .path(pipe_path.as_str())
            .accept_remote(false);

        if user_sid.starts_with("S-") {
            // DACL chỉ cho phép chính User SID hiện tại truy cập toàn quyền (GA).
            let sddl = format!("D:(A;;GA;;;{user_sid})");
            if let Ok(u16_sddl) = U16CString::from_str(&sddl) {
                match SecurityDescriptor::deserialize(&u16_sddl) {
                    Ok(sd) => {
                        opts = opts.security_descriptor(Some(sd));
                    }
                    Err(err) => {
                        warn!(error = %err, "Failed to build SDDL security descriptor; using default ACL");
                    }
                }
            }
        }

        let listener = opts
            .create_duplex::<pipe_mode::Bytes>()
            .map_err(|e| format!("Failed to bind IPC pipe {pipe_path}: {e}"))?;

        info!(pipe = %pipe_path, "IPC Named Pipe server listening");

        let bc_clone = broadcaster.clone();
        let stop_clone = Arc::clone(&shutdown);
        let next_client_id = Arc::new(AtomicU64::new(1));

        thread::Builder::new()
            .name("vocalis-ipc-accept".to_string())
            .spawn(move || {
                for conn in listener.incoming() {
                    if stop_clone.load(Ordering::Acquire) {
                        break;
                    }
                    let stream = match conn {
                        Ok(s) => s,
                        Err(err) => {
                            warn!(error = %err, "IPC accept error");
                            thread::sleep(Duration::from_millis(50));
                            continue;
                        }
                    };

                    let client_id = next_client_id.fetch_add(1, Ordering::Relaxed);
                    let (recv_half, mut send_half) = stream.split();
                    let (out_tx, out_rx) = bounded::<IpcServerMessage>(128);
                    let slot = Arc::new(ClientSlot {
                        tx: out_tx.clone(),
                        mic_level_subscribed: AtomicBool::new(false),
                    });

                    if let Ok(mut map) = bc_clone.clients.lock() {
                        map.insert(client_id, slot);
                    }
                    debug!(client_id, "IPC client connected");

                    // Luồng ghi JSON lines cho client.
                    let bc_w = bc_clone.clone();
                    let _ = thread::Builder::new()
                        .name(format!("vocalis-ipc-w-{client_id}"))
                        .spawn(move || {
                            while let Ok(msg) = out_rx.recv() {
                                if let Ok(mut line) = serde_json::to_string(&msg) {
                                    line.push('\n');
                                    if send_half.write_all(line.as_bytes()).is_err()
                                        || send_half.flush().is_err()
                                    {
                                        break;
                                    }
                                }
                            }
                            if let Ok(mut map) = bc_w.clients.lock() {
                                map.remove(&client_id);
                            }
                        });

                    // Luồng đọc JSON lines từ client.
                    let req_tx_c = req_tx.clone();
                    let bc_r = bc_clone.clone();
                    let out_tx_r = out_tx;
                    let _ = thread::Builder::new()
                        .name(format!("vocalis-ipc-r-{client_id}"))
                        .spawn(move || {
                            let mut reader = BufReader::new(recv_half);
                            let mut line = String::new();
                            loop {
                                line.clear();
                                match reader.read_line(&mut line) {
                                    Ok(0) => break, // EOF
                                    Ok(_) => {
                                        let trimmed = line.trim();
                                        if trimmed.is_empty() {
                                            continue;
                                        }
                                        match serde_json::from_str::<IpcRequest>(trimmed) {
                                            Ok(req) => {
                                                let (reply_tx, reply_rx) = bounded(1);
                                                if req_tx_c
                                                    .send(IpcEnvelope {
                                                        client_id,
                                                        req,
                                                        reply_tx,
                                                    })
                                                    .is_err()
                                                {
                                                    break;
                                                }
                                                if let Ok(resp) =
                                                    reply_rx.recv_timeout(Duration::from_secs(30))
                                                {
                                                    let _ = out_tx_r
                                                        .send(IpcServerMessage::Response(resp));
                                                }
                                            }
                                            Err(err) => {
                                                let resp = IpcResponse::err(
                                                    0,
                                                    format!("Invalid JSON request: {err}"),
                                                );
                                                let _ =
                                                    out_tx_r.send(IpcServerMessage::Response(resp));
                                            }
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                            if let Ok(mut map) = bc_r.clients.lock() {
                                map.remove(&client_id);
                            }
                            debug!(client_id, "IPC client disconnected");
                        });
                }
            })
            .map_err(|e| format!("Failed to spawn IPC accept thread: {e}"))?;
    }

    #[cfg(not(windows))]
    {
        let _ = (req_tx, pipe_path);
    }

    Ok((broadcaster, shutdown))
}

/// Gửi yêu cầu `OpenSettings` từ instance thứ 2 sang instance đang chạy rồi thoát.
pub fn notify_running_instance_open_settings(user_sid: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use interprocess::ConnectWaitMode;
        use interprocess::os::windows::named_pipe::{DuplexPipeStream, pipe_mode};

        let pipe_path = pipe_path_for_sid(user_sid);
        let mut stream = DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path_with_wait_mode(
            pipe_path.as_str(),
            ConnectWaitMode::Timeout(Duration::from_secs(2)),
        )
        .map_err(|e| format!("Failed to connect to running Vocalis instance: {e}"))?;

        let req = IpcRequest {
            id: 1,
            cmd: IpcCommand::OpenSettings,
        };
        let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        line.push('\n');
        stream
            .write_all(line.as_bytes())
            .and_then(|()| stream.flush())
            .map_err(|e| format!("Failed to write OpenSettings IPC: {e}"))?;

        let mut reader = BufReader::new(stream);
        let mut reply = String::new();
        let _ = reader.read_line(&mut reply);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = user_sid;
        Ok(())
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
                // SAFETY: Đóng token handle của chính tiến trình.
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
        // SAFETY: Mở token của tiến trình hiện tại với quyền `TOKEN_QUERY`.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
        let _tok_guard = OwnedHandle(token);

        let mut needed: u32 = 0;
        // SAFETY: Truy vấn kích thước buffer cho `TokenUser`.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        // SAFETY: Đọc `TOKEN_USER` vào buffer đúng kích thước `needed`.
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

        // SAFETY: Buffer chứa `TOKEN_USER` hợp lệ từ `GetTokenInformation`.
        let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
        let mut sid_str = PWSTR::null();
        // SAFETY: Chuyển SID sang chuỗi UTF-16; giải phóng qua `LocalFreeGuard`.
        unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_str) }.ok()?;
        let _free_guard = LocalFreeGuard(sid_str.0.cast());

        // SAFETY: `sid_str` là con trỏ UTF-16 kết thúc bằng NUL hợp lệ.
        unsafe { sid_str.to_string().ok() }
    }
}
