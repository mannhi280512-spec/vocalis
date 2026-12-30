use std::thread;
use std::time::Duration;

use crate::action::KeyCode;
use crate::error::InputError;
use crate::traits::KeyboardBackend;

/// RAII guard đảm bảo mọi phím modifier đã nhấn xuống LUÔN được nhả ra theo thứ tự ngược trong `Drop`,
/// kể cả khi thao tác ở giữa trả lỗi sớm qua `?` (mục 5.8, AC Phase 2).
pub struct ModifierGuard<'a, K: KeyboardBackend + ?Sized> {
    kb: &'a mut K,
    held: Vec<KeyCode>,
    use_scancode: bool,
}

impl<'a, K: KeyboardBackend + ?Sized> ModifierGuard<'a, K> {
    #[must_use]
    pub fn new(kb: &'a mut K, use_scancode: bool) -> Self {
        Self {
            kb,
            held: Vec::with_capacity(4),
            use_scancode,
        }
    }

    pub fn press_modifier(&mut self, key: KeyCode) -> Result<(), InputError> {
        self.kb.send_key(key, true, self.use_scancode)?;
        self.held.push(key);
        Ok(())
    }

    pub fn tap_key(&mut self, key: KeyCode) -> Result<(), InputError> {
        self.kb.send_key(key, true, self.use_scancode)?;
        self.kb.send_key(key, false, self.use_scancode)?;
        Ok(())
    }
}

impl<K: KeyboardBackend + ?Sized> Drop for ModifierGuard<'_, K> {
    fn drop(&mut self) {
        while let Some(key) = self.held.pop() {
            let _ = self.kb.send_key(key, false, self.use_scancode);
        }
    }
}

/// Nhấn tổ hợp phím an toàn qua `ModifierGuard`.
/// Với tổ hợp điều khiển hệ thống (`Win+*`, `Alt+*`, `Ctrl+Shift+*`), chèn nhịp nghỉ nhỏ (12 ms)
/// để Windows Shell / Start Menu / Windows Settings nhận ổn định 100% mà không làm kẹt phím.
pub fn send_combo_safely<K: KeyboardBackend + ?Sized>(
    kb: &mut K,
    modifiers: &[KeyCode],
    key: KeyCode,
    use_scancode: bool,
) -> Result<(), InputError> {
    let needs_shell_settle = modifiers
        .iter()
        .any(|m| matches!(*m, KeyCode::LWIN | KeyCode::RWIN | KeyCode::ALT))
        || modifiers.len() >= 2;

    let mut guard = ModifierGuard::new(kb, use_scancode);
    for &m in modifiers {
        guard.press_modifier(m)?;
    }
    if needs_shell_settle {
        thread::sleep(Duration::from_millis(12));
    }
    guard.tap_key(key)?;
    if needs_shell_settle {
        thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingMockKb {
        events: Vec<(KeyCode, bool)>,
        fail_on_key: Option<KeyCode>,
    }

    impl KeyboardBackend for FailingMockKb {
        fn send_key(
            &mut self,
            key: KeyCode,
            down: bool,
            _use_scancode: bool,
        ) -> Result<(), InputError> {
            if down && self.fail_on_key == Some(key) {
                return Err(InputError::SendInputFailed {
                    sent: 0,
                    expected: 1,
                    os_err: 5,
                });
            }
            self.events.push((key, down));
            Ok(())
        }

        fn release_all_modifiers(&mut self) -> Result<(), InputError> {
            Ok(())
        }
    }

    #[test]
    fn modifier_guard_releases_in_reverse_order_on_mid_combo_error() {
        let mut kb = FailingMockKb {
            events: Vec::new(),
            fail_on_key: Some(KeyCode(b'S' as u16)),
        };

        let res = send_combo_safely(
            &mut kb,
            &[KeyCode::CTRL, KeyCode::SHIFT],
            KeyCode(b'S' as u16),
            false,
        );
        assert!(res.is_err());

        // Dù phím 'S' lỗi giữa chừng, Shift rồi Ctrl BẮT BUỘC được nhả theo thứ tự ngược!
        assert_eq!(
            kb.events,
            vec![
                (KeyCode::CTRL, true),
                (KeyCode::SHIFT, true),
                (KeyCode::SHIFT, false),
                (KeyCode::CTRL, false),
            ]
        );
    }
}
