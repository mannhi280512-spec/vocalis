use std::thread;
use std::time::Duration;

use unicode_normalization::UnicodeNormalization;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
    VK_RETURN, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::action::{InjectStrategy, KeyCode};
use crate::error::InputError;
use crate::keys::send_combo_safely;
use crate::traits::{ClipboardAccess, TextInjector};
use crate::win::clipboard::WinClipboard;
use crate::win::sendinput::{WinKeyboardBackend, send_inputs};

/// Kích thước lô tối đa khi gõ bằng `KEYEVENTF_UNICODE` (mục 5.2).
const UNICODE_BATCH_CHARS: usize = 64;
/// Khoảng nghỉ giữa các lô để ứng dụng chậm kịp xử lý.
const UNICODE_BATCH_DELAY_MS: u64 = 6;

#[derive(Debug, Default, Clone, Copy)]
pub struct WinTextInjector;

impl WinTextInjector {
    fn current_hwnd() -> isize {
        // SAFETY: `GetForegroundWindow` chỉ truy vấn HWND foreground hiện tại.
        unsafe { GetForegroundWindow().0 as isize }
    }

    fn inject_unicode(&mut self, nfc: &str, expected_hwnd: isize) -> Result<usize, InputError> {
        let mut total_units = 0usize;
        let mut batch: Vec<INPUT> = Vec::with_capacity(UNICODE_BATCH_CHARS * 4);
        let mut chars_in_batch = 0usize;

        for ch in nfc.chars() {
            if expected_hwnd != 0 && Self::current_hwnd() != expected_hwnd {
                return Err(InputError::ForegroundChanged);
            }

            if ch == '\n' {
                push_vk_tap(&mut batch, VK_RETURN);
                total_units += 1;
            } else if ch == '\t' {
                push_vk_tap(&mut batch, VK_TAB);
                total_units += 1;
            } else if ch == '\r' {
                continue;
            } else {
                let mut utf16 = [0u16; 2];
                let slice = ch.encode_utf16(&mut utf16);
                for unit in slice.iter().copied() {
                    push_unicode_unit(&mut batch, unit);
                    total_units += 1;
                }
            }

            chars_in_batch += 1;
            if chars_in_batch >= UNICODE_BATCH_CHARS {
                send_inputs(&batch)?;
                batch.clear();
                chars_in_batch = 0;
                thread::sleep(Duration::from_millis(UNICODE_BATCH_DELAY_MS));
            }
        }

        if !batch.is_empty() {
            if expected_hwnd != 0 && Self::current_hwnd() != expected_hwnd {
                return Err(InputError::ForegroundChanged);
            }
            send_inputs(&batch)?;
        }

        Ok(total_units)
    }

    fn inject_clipboard(
        &mut self,
        nfc: &str,
        restore_delay_ms: u32,
        expected_hwnd: isize,
    ) -> Result<usize, InputError> {
        if expected_hwnd != 0 && Self::current_hwnd() != expected_hwnd {
            return Err(InputError::ForegroundChanged);
        }

        let mut clip = WinClipboard;
        let saved = clip.get_unicode_text().ok().flatten();
        clip.set_unicode_text_excluded(nfc)?;

        let mut kb = WinKeyboardBackend;
        let paste_res = send_combo_safely(&mut kb, &[KeyCode::CTRL], KeyCode(b'V' as u16), false);

        thread::sleep(Duration::from_millis(u64::from(restore_delay_ms.max(50))));
        if let Some(prev) = saved {
            let _ = clip.set_unicode_text_excluded(&prev);
        }

        paste_res?;
        Ok(nfc.encode_utf16().count())
    }
}

fn push_vk_tap(out: &mut Vec<INPUT>, vk: VIRTUAL_KEY) {
    out.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
    out.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

fn push_unicode_unit(out: &mut Vec<INPUT>, unit: u16) {
    out.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
    out.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

impl TextInjector for WinTextInjector {
    fn inject(
        &mut self,
        text_nfc: &str,
        strategy: InjectStrategy,
        clipboard_restore_delay_ms: u32,
        expected_hwnd: isize,
    ) -> Result<usize, InputError> {
        let nfc: String = text_nfc.nfc().collect();
        if nfc.is_empty() {
            return Ok(0);
        }
        match strategy {
            InjectStrategy::Clipboard => {
                self.inject_clipboard(&nfc, clipboard_restore_delay_ms, expected_hwnd)
            }
            InjectStrategy::Unicode | InjectStrategy::Auto => {
                self.inject_unicode(&nfc, expected_hwnd)
            }
        }
    }
}
