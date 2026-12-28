//! System Tray Win32 (`Shell_NotifyIconW`) + menu ngữ cảnh + phục hồi `TaskbarCreated`
//! và phím tắt toàn cục tạm dừng micro cho người chăm sóc (`RegisterHotKey`).

use core_common::{LangChoice, TargetMode};

/// Hành động người dùng chọn từ System Tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    ToggleSleepWake,
    SetMode(TargetMode),
    SetLanguage(LangChoice),
    TogglePauseMic,
    OpenSettings,
    Quit,
}

#[cfg(windows)]
pub use win_tray::*;

#[cfg(windows)]
mod win_tray {
    use std::mem::size_of;

    use core_common::{Lang, LangChoice, MicStatus, ModeSummary, TargetMode};
    use tracing::{info, warn};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
        UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, GetCursorPos, HICON,
        LR_DEFAULTCOLOR, MF_CHECKED, MF_SEPARATOR, MF_STRING, PostMessageW, SetForegroundWindow,
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenuEx, WM_NULL,
    };
    use windows::core::PCWSTR;

    use super::TrayAction;
    use crate::raii::{OwnedHicon, OwnedHmenu};

    pub const WM_APP_TRAY: u32 = 0x8000 + 2;
    pub const CARETAKER_HOTKEY_ID: i32 = 0x5643; // 'VC'

    const TRAY_UID: u32 = 1;

    const CMD_TOGGLE_WAKE: u32 = 1001;
    const CMD_MODE_COMMAND: u32 = 1002;
    const CMD_MODE_DICTATION: u32 = 1003;
    const CMD_MODE_GRID: u32 = 1004;
    const CMD_LANG_VI: u32 = 1005;
    const CMD_LANG_EN: u32 = 1006;
    const CMD_TOGGLE_PAUSE: u32 = 1007;
    const CMD_OPEN_SETTINGS: u32 = 1008;
    const CMD_QUIT: u32 = 1009;

    const ICO_SLEEP: &[u8] = include_bytes!("../../../assets/icons/sleep.ico");
    const ICO_COMMAND: &[u8] = include_bytes!("../../../assets/icons/command.ico");
    const ICO_DICTATION: &[u8] = include_bytes!("../../../assets/icons/dictation.ico");
    const ICO_GRID: &[u8] = include_bytes!("../../../assets/icons/grid.ico");
    const ICO_PAUSED: &[u8] = include_bytes!("../../../assets/icons/paused.ico");
    const ICO_MIC_ERROR: &[u8] = include_bytes!("../../../assets/icons/mic_error.ico");

    struct TrayIcons {
        sleep: Option<OwnedHicon>,
        command: Option<OwnedHicon>,
        dictation: Option<OwnedHicon>,
        grid: Option<OwnedHicon>,
        paused: Option<OwnedHicon>,
        mic_error: Option<OwnedHicon>,
    }

    impl TrayIcons {
        fn load_all() -> Self {
            Self {
                sleep: load_ico_bytes(ICO_SLEEP),
                command: load_ico_bytes(ICO_COMMAND),
                dictation: load_ico_bytes(ICO_DICTATION),
                grid: load_ico_bytes(ICO_GRID),
                paused: load_ico_bytes(ICO_PAUSED),
                mic_error: load_ico_bytes(ICO_MIC_ERROR),
            }
        }

        fn select(&self, mode: ModeSummary, mic: &MicStatus) -> HICON {
            let pick = if matches!(
                mic,
                MicStatus::PrivacyBlocked | MicStatus::Reconnecting { .. }
            ) {
                self.mic_error.as_ref()
            } else if matches!(mic, MicStatus::Paused) {
                self.paused.as_ref()
            } else {
                match mode {
                    ModeSummary::Sleeping => self.sleep.as_ref(),
                    ModeSummary::Command | ModeSummary::Confirm => self.command.as_ref(),
                    ModeSummary::Dictation => self.dictation.as_ref(),
                    ModeSummary::Grid => self.grid.as_ref(),
                    ModeSummary::Paused => self.paused.as_ref(),
                }
            };
            pick.or(self.sleep.as_ref())
                .map(OwnedHicon::handle)
                .unwrap_or_default()
        }
    }

    /// Parse file `.ico` (chứa ảnh PNG 32×32) và tạo `HICON` qua `CreateIconFromResourceEx`.
    fn load_ico_bytes(ico: &[u8]) -> Option<OwnedHicon> {
        // ICONDIR (6 bytes) + 1 ICONDIRENTRY (16 bytes) = 22 bytes tối thiểu.
        if ico.len() < 22 {
            return None;
        }
        let size = u32::from_le_bytes([ico[14], ico[15], ico[16], ico[17]]) as usize;
        let offset = u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]) as usize;
        let end = offset.checked_add(size)?;
        let payload = ico.get(offset..end)?;
        // SAFETY: `payload` là buffer PNG/DIB hợp lệ bên trong file ICO nhúng sẵn;
        // `CreateIconFromResourceEx` trả về `HICON` thuộc quyền sở hữu của caller (`OwnedHicon`).
        let hicon = unsafe {
            CreateIconFromResourceEx(payload, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).ok()?
        };
        if hicon.0.is_null() {
            None
        } else {
            Some(OwnedHicon(hicon))
        }
    }

    /// Quản lý biểu tượng System Tray trên UI thread.
    pub struct TrayController {
        hwnd: HWND,
        icons: TrayIcons,
        mode: ModeSummary,
        lang: Lang,
        mic: MicStatus,
        added: bool,
    }

    impl TrayController {
        pub fn create(hwnd: HWND, mode: ModeSummary, lang: Lang, mic: MicStatus) -> Self {
            let icons = TrayIcons::load_all();
            let mut ctrl = Self {
                hwnd,
                icons,
                mode,
                lang,
                mic,
                added: false,
            };
            ctrl.add_icon();
            ctrl
        }

        fn add_icon(&mut self) {
            let nid = self.build_nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
            // SAFETY: `self.hwnd` hợp lệ trên UI thread; `nid.cbSize` đúng kích thước struct.
            let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
            self.added = ok;
            if ok {
                info!("System Tray icon registered");
            } else {
                warn!("Shell_NotifyIconW(NIM_ADD) failed");
            }
        }

        /// Phục hồi biểu tượng sau khi Explorer khởi động lại (`TaskbarCreated`).
        pub fn on_taskbar_created(&mut self) {
            info!("TaskbarCreated received; re-adding tray icon");
            self.add_icon();
        }

        pub fn update_state(&mut self, mode: ModeSummary, lang: Lang, mic: MicStatus) {
            self.mode = mode;
            self.lang = lang;
            self.mic = mic;
            if !self.added {
                self.add_icon();
                return;
            }
            let nid = self.build_nid(NIF_ICON | NIF_TIP);
            // SAFETY: Cập nhật icon & tooltip trên cùng UI thread.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }

        pub fn show_balloon(&self, title: &str, message: &str) {
            if !self.added {
                return;
            }
            let mut nid = self.build_nid(NIF_INFO);
            nid.dwInfoFlags = NIIF_INFO;
            copy_wide_trunc(title, &mut nid.szInfoTitle);
            copy_wide_trunc(message, &mut nid.szInfo);
            // SAFETY: Hiển thị thông báo balloon từ tray icon.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }

        /// Hiện menu ngữ cảnh chuột phải tại vị trí con trỏ và trả `TrayAction` nếu người dùng chọn.
        pub fn show_context_menu(&self) -> Option<TrayAction> {
            // SAFETY: Tạo popup menu tạm, giải phóng tự động qua `OwnedHmenu`.
            let hmenu = OwnedHmenu(unsafe { CreatePopupMenu() }.ok()?);
            let vi = self.lang == Lang::Vi;

            let wake_label = if self.mode == ModeSummary::Sleeping {
                if vi { "Đánh thức" } else { "Wake up" }
            } else if vi {
                "Đi ngủ"
            } else {
                "Go to sleep"
            };
            append_item(hmenu.handle(), CMD_TOGGLE_WAKE, wake_label, false);
            append_sep(hmenu.handle());

            append_item(
                hmenu.handle(),
                CMD_MODE_COMMAND,
                if vi {
                    "Chế độ: Lệnh"
                } else {
                    "Mode: Command"
                },
                self.mode == ModeSummary::Command,
            );
            append_item(
                hmenu.handle(),
                CMD_MODE_DICTATION,
                if vi {
                    "Chế độ: Đọc chính tả"
                } else {
                    "Mode: Dictation"
                },
                self.mode == ModeSummary::Dictation,
            );
            append_item(
                hmenu.handle(),
                CMD_MODE_GRID,
                if vi {
                    "Chế độ: Lưới chuột"
                } else {
                    "Mode: Mouse Grid"
                },
                self.mode == ModeSummary::Grid,
            );
            append_sep(hmenu.handle());

            append_item(
                hmenu.handle(),
                CMD_LANG_VI,
                "Ngôn ngữ: Tiếng Việt (VI)",
                self.lang == Lang::Vi,
            );
            append_item(
                hmenu.handle(),
                CMD_LANG_EN,
                "Language: English (EN)",
                self.lang == Lang::En,
            );
            append_sep(hmenu.handle());

            let pause_label = if self.mode == ModeSummary::Paused {
                if vi {
                    "Tiếp tục nghe micro"
                } else {
                    "Resume microphone"
                }
            } else if vi {
                "Tạm dừng micro"
            } else {
                "Pause microphone"
            };
            append_item(
                hmenu.handle(),
                CMD_TOGGLE_PAUSE,
                pause_label,
                self.mode == ModeSummary::Paused,
            );
            append_item(
                hmenu.handle(),
                CMD_OPEN_SETTINGS,
                if vi {
                    "Mở Cài đặt Vocalis..."
                } else {
                    "Open Vocalis Settings..."
                },
                false,
            );
            append_sep(hmenu.handle());
            append_item(
                hmenu.handle(),
                CMD_QUIT,
                if vi { "Thoát Vocalis" } else { "Quit Vocalis" },
                false,
            );

            let mut pt = POINT::default();
            // SAFETY: Lấy tọa độ con trỏ chuột và đặt foreground trước khi `TrackPopupMenuEx`
            // (quy ước chuẩn Microsoft để menu tự đóng khi click ra ngoài).
            let cmd = unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = SetForegroundWindow(self.hwnd);
                let chosen = TrackPopupMenuEx(
                    hmenu.handle(),
                    (TPM_RETURNCMD
                        | TPM_RIGHTBUTTON
                        | TPM_NONOTIFY
                        | TPM_LEFTALIGN
                        | TPM_BOTTOMALIGN)
                        .0,
                    pt.x,
                    pt.y,
                    self.hwnd,
                    None,
                );
                let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                chosen.0 as u32
            };

            match cmd {
                CMD_TOGGLE_WAKE => Some(TrayAction::ToggleSleepWake),
                CMD_MODE_COMMAND => Some(TrayAction::SetMode(TargetMode::Command)),
                CMD_MODE_DICTATION => Some(TrayAction::SetMode(TargetMode::Dictation)),
                CMD_MODE_GRID => Some(TrayAction::SetMode(TargetMode::Grid)),
                CMD_LANG_VI => Some(TrayAction::SetLanguage(LangChoice::Vi)),
                CMD_LANG_EN => Some(TrayAction::SetLanguage(LangChoice::En)),
                CMD_TOGGLE_PAUSE => Some(TrayAction::TogglePauseMic),
                CMD_OPEN_SETTINGS => Some(TrayAction::OpenSettings),
                CMD_QUIT => Some(TrayAction::Quit),
                _ => None,
            }
        }

        fn build_nid(
            &self,
            flags: windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS,
        ) -> NOTIFYICONDATAW {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                uFlags: flags,
                uCallbackMessage: WM_APP_TRAY,
                hIcon: self.icons.select(self.mode, &self.mic),
                ..Default::default()
            };
            let tip = format_tooltip(self.mode, self.lang, &self.mic);
            copy_wide_trunc(&tip, &mut nid.szTip);
            nid
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_UID,
                    ..Default::default()
                };
                // SAFETY: Gỡ icon khỏi System Tray khi thoát sạch.
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
                self.added = false;
            }
        }
    }

    fn format_tooltip(mode: ModeSummary, lang: Lang, mic: &MicStatus) -> String {
        let mode_str = match mode {
            ModeSummary::Sleeping => "Đang ngủ",
            ModeSummary::Command => "Đang nghe lệnh",
            ModeSummary::Dictation => "Đang đọc chính tả",
            ModeSummary::Grid => "Lưới chuột",
            ModeSummary::Confirm => "Chờ xác nhận",
            ModeSummary::Paused => "Tạm dừng micro",
        };
        let mic_str = match mic {
            MicStatus::Ok { .. } => "",
            MicStatus::Reconnecting { .. } => " · Đang nối lại mic",
            MicStatus::PrivacyBlocked => " · Micro bị chặn",
            MicStatus::Paused => " · Tạm dừng micro",
        };
        format!(
            "Vocalis — {mode_str} [{}]{mic_str}",
            lang.as_code().to_uppercase()
        )
    }

    fn append_item(
        hmenu: windows::Win32::UI::WindowsAndMessaging::HMENU,
        id: u32,
        text: &str,
        checked: bool,
    ) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut flags = MF_STRING;
        if checked {
            flags |= MF_CHECKED;
        }
        // SAFETY: `hmenu` hợp lệ, `wide` kết thúc bằng NUL.
        let _ = unsafe { AppendMenuW(hmenu, flags, id as usize, PCWSTR(wide.as_ptr())) };
    }

    fn append_sep(hmenu: windows::Win32::UI::WindowsAndMessaging::HMENU) {
        // SAFETY: Thêm đường ngăn cách menu.
        let _ = unsafe { AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null()) };
    }

    fn copy_wide_trunc(src: &str, dst: &mut [u16]) {
        if dst.is_empty() {
            return;
        }
        dst.fill(0);
        let max_chars = dst.len() - 1;
        for (i, unit) in src.encode_utf16().take(max_chars).enumerate() {
            dst[i] = unit;
        }
    }

    /// Parse chuỗi hotkey kiểu `"Ctrl+Alt+Shift+P"` thành `(HOT_KEY_MODIFIERS, vk)`.
    #[must_use]
    pub fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut mods = MOD_NOREPEAT;
        let mut vk: Option<u32> = None;
        for part in trimmed.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods |= MOD_CONTROL,
                "alt" => mods |= MOD_ALT,
                "shift" => mods |= MOD_SHIFT,
                "win" | "super" => mods |= MOD_WIN,
                single if single.len() == 1 => {
                    let b = single.as_bytes()[0].to_ascii_uppercase();
                    if b.is_ascii_alphanumeric() {
                        vk = Some(u32::from(b));
                    } else {
                        return None;
                    }
                }
                f if f.starts_with('f') => {
                    let n: u32 = f[1..].parse().ok()?;
                    if (1..=24).contains(&n) {
                        vk = Some(0x70 + (n - 1));
                    } else {
                        return None;
                    }
                }
                "pause" => vk = Some(0x13),
                "space" => vk = Some(0x20),
                _ => return None,
            }
        }
        Some((mods, vk?))
    }

    /// Đăng ký (hoặc cập nhật) phím tắt toàn cục tạm dừng micro cho người chăm sóc.
    pub fn register_caretaker_hotkey(hwnd: HWND, spec: &str) -> bool {
        // SAFETY: Hủy đăng ký cũ (nếu có) trước khi đăng ký lại.
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), CARETAKER_HOTKEY_ID);
        }
        let Some((mods, vk)) = parse_hotkey(spec) else {
            return false;
        };
        // SAFETY: Đăng ký phím tắt toàn cục gắn với cửa sổ coordinator trên UI thread.
        let ok = unsafe { RegisterHotKey(Some(hwnd), CARETAKER_HOTKEY_ID, mods, vk) }.is_ok();
        if ok {
            info!(hotkey = %spec, "Registered caretaker pause global hotkey");
        } else {
            warn!(hotkey = %spec, "Failed to register caretaker pause global hotkey");
        }
        ok
    }

    pub fn unregister_caretaker_hotkey(hwnd: HWND) {
        // SAFETY: Hủy đăng ký phím tắt khi thoát UI thread.
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), CARETAKER_HOTKEY_ID);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::win_tray::parse_hotkey;

    #[test]
    fn parses_default_caretaker_hotkey() {
        let parsed = parse_hotkey("Ctrl+Alt+Shift+P");
        assert!(parsed.is_some());
        let (_mods, vk) = parsed.unwrap();
        assert_eq!(vk, u32::from(b'P'));
        assert!(parse_hotkey("").is_none());
        assert!(parse_hotkey("Ctrl+F12").is_some());
    }
}
