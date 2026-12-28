use crate::action::{InjectStrategy, KeyCode, MouseButton, ScrollDir};
use crate::error::InputError;

/// Thông tin cửa sổ foreground hiện tại phục vụ kiểm tra UIPI, Secure Desktop và `per_app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundInfo {
    /// Định danh mờ của cửa sổ (HWND trên Windows) để kiểm tra xem cửa sổ có đổi giữa lúc gõ không.
    pub window_handle: isize,
    /// Tên file `.exe` của tiến trình foreground (vd `"WindowsTerminal.exe"`).
    pub exe_name: Option<String>,
    /// True nếu cửa sổ đích có integrity level cao hơn tiến trình hiện tại (bị UIPI chặn).
    pub is_elevated_above_self: bool,
    /// True nếu hệ thống đang ở Secure Desktop (UAC / Lock screen / Ctrl+Alt+Del).
    pub is_secure_desktop: bool,
}

pub trait MouseBackend: Send {
    fn move_abs_virtual(&mut self, x_px: i32, y_px: i32) -> Result<(), InputError>;
    fn move_rel(&mut self, dx: i32, dy: i32) -> Result<(), InputError>;
    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), InputError>;
    fn scroll(&mut self, direction: ScrollDir, amount: i32) -> Result<(), InputError>;
}

pub trait KeyboardBackend: Send {
    fn send_key(&mut self, key: KeyCode, down: bool, use_scancode: bool) -> Result<(), InputError>;
    fn release_all_modifiers(&mut self) -> Result<(), InputError>;
}

pub trait TextInjector: Send {
    /// Gõ chuỗi đã chuẩn hóa NFC; trả về số lượng UTF-16 code units đã chèn thành công.
    fn inject(
        &mut self,
        text_nfc: &str,
        strategy: InjectStrategy,
        clipboard_restore_delay_ms: u32,
        expected_hwnd: isize,
    ) -> Result<usize, InputError>;
}

pub trait ClipboardAccess: Send {
    fn get_unicode_text(&mut self) -> Result<Option<String>, InputError>;
    fn set_unicode_text_excluded(&mut self, text: &str) -> Result<(), InputError>;
}

pub trait AppLauncher: Send + Sync {
    fn launch(
        &self,
        target: &str,
        args: &[String],
        working_dir: Option<&str>,
    ) -> Result<(), InputError>;
}

pub trait ForegroundProbe: Send + Sync {
    fn inspect(&self) -> ForegroundInfo;
}

pub trait ImeDetector: Send + Sync {
    fn detect_active_ime(&self) -> Option<String>;
}
