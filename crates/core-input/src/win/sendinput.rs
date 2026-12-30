use std::mem::size_of;

use windows::Win32::Foundation::GetLastError;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyExW,
    SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WHEEL_DELTA,
};

use crate::action::{KeyCode, MouseButton, ScrollDir};
use crate::error::InputError;
use crate::traits::{KeyboardBackend, MouseBackend};

/// Gửi mảng `INPUT` qua Win32 `SendInput` và kiểm tra đầy đủ số sự kiện đã chèn.
pub(crate) fn send_inputs(inputs: &[INPUT]) -> Result<(), InputError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let expected = inputs.len() as u32;
    // SAFETY: `inputs` là slice hợp lệ với `size_of::<INPUT>() as i32` khớp cấu trúc Win32 `INPUT`.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent != expected {
        // SAFETY: `GetLastError` đọc mã lỗi thread-local của Win32 ngay sau khi `SendInput` thất bại.
        let os_err = unsafe { GetLastError().0 };
        return Err(InputError::SendInputFailed {
            sent,
            expected,
            os_err,
        });
    }
    Ok(())
}

/// Chuẩn hóa tọa độ pixel vật lý `(x_px, y_px)` trên virtual screen (hỗ trợ màn hình tọa độ âm)
/// sang không gian `0..=65535` của `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`.
#[must_use]
pub fn normalize_virtual_coords(
    x_px: i32,
    y_px: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> (i32, i32) {
    let denom_x = (vw - 1).max(1) as f64;
    let denom_y = (vh - 1).max(1) as f64;
    let nx = (((x_px - vx) as f64) * 65535.0 / denom_x).round() as i32;
    let ny = (((y_px - vy) as f64) * 65535.0 / denom_y).round() as i32;
    (nx.clamp(0, 65535), ny.clamp(0, 65535))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WinMouseBackend;

impl MouseBackend for WinMouseBackend {
    fn move_abs_virtual(&mut self, x_px: i32, y_px: i32) -> Result<(), InputError> {
        // SAFETY: `GetSystemMetrics` chỉ đọc thông số màn hình hệ thống.
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let (dx, dy) = normalize_virtual_coords(x_px, y_px, vx, vy, vw, vh);
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input])
    }

    fn move_rel(&mut self, dx: i32, dy: i32) -> Result<(), InputError> {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input])
    }

    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), InputError> {
        let flags: MOUSE_EVENT_FLAGS = match (button, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input])
    }

    fn scroll(&mut self, direction: ScrollDir, amount: i32) -> Result<(), InputError> {
        let clicks = amount.clamp(1, 50);
        let delta = WHEEL_DELTA as i32 * clicks;
        let (flags, data) = match direction {
            ScrollDir::Up => (MOUSEEVENTF_WHEEL, delta as u32),
            ScrollDir::Down => (MOUSEEVENTF_WHEEL, (-delta) as u32),
            ScrollDir::Right => (MOUSEEVENTF_HWHEEL, delta as u32),
            ScrollDir::Left => (MOUSEEVENTF_HWHEEL, (-delta) as u32),
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input])
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WinKeyboardBackend;

fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2C | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5 | 0xAD..=0xB3
    )
}

impl KeyboardBackend for WinKeyboardBackend {
    fn send_key(&mut self, key: KeyCode, down: bool, use_scancode: bool) -> Result<(), InputError> {
        // SAFETY: `MapVirtualKeyExW` chỉ tra cứu bảng ánh xạ VK -> scancode hiện tại.
        let scan = unsafe { MapVirtualKeyExW(u32::from(key.0), MAPVK_VK_TO_VSC, None) } as u16;
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        if is_extended_vk(key.0) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let w_vk = if use_scancode && scan != 0 {
            flags |= KEYEVENTF_SCANCODE;
            VIRTUAL_KEY(0)
        } else {
            VIRTUAL_KEY(key.0)
        };

        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: w_vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input])
    }

    fn release_all_modifiers(&mut self) -> Result<(), InputError> {
        // Nhả tất cả các phím modifier (trái/phải/chung) để đảm bảo không bao giờ kẹt phím.
        let mods = [
            KeyCode::CTRL,
            KeyCode::ALT,
            KeyCode::SHIFT,
            KeyCode::LWIN,
            KeyCode::RWIN,
            KeyCode(0xA0), // LSHIFT
            KeyCode(0xA1), // RSHIFT
            KeyCode(0xA2), // LCONTROL
            KeyCode(0xA3), // RCONTROL
            KeyCode(0xA4), // LMENU
            KeyCode(0xA5), // RMENU
        ];
        for k in mods {
            let _ = self.send_key(k, false, false);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_negative_left_monitor_coordinates() {
        // Màn hình phụ 1920x1080 đặt bên trái màn chính 1920x1080: virtual X = -1920..1920 (width 3840)
        let (x_left, y_top) = normalize_virtual_coords(-1920, 0, -1920, 0, 3840, 1080);
        assert_eq!(x_left, 0);
        assert_eq!(y_top, 0);

        let (x_mid, y_mid) = normalize_virtual_coords(0, 540, -1920, 0, 3840, 1080);
        assert!((x_mid - 32768).abs() <= 20);
        assert!((y_mid - 32768).abs() <= 40);

        let (x_right, y_bot) = normalize_virtual_coords(1919, 1079, -1920, 0, 3840, 1080);
        assert_eq!(x_right, 65535);
        assert_eq!(y_bot, 65535);
    }
}
