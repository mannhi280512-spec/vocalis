use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;

use tracing::{debug, warn};
use unicode_normalization::UnicodeNormalization;

use crate::action::{Action, BuiltinCmd, InjectStrategy, KeyCode};
use crate::error::InputError;
use crate::keys::send_combo_safely;
use crate::traits::{
    AppLauncher, ForegroundProbe, ImeDetector, KeyboardBackend, MouseBackend, TextInjector,
};

/// Cấu hình chạy của `InputExecutor`.
#[derive(Debug, Clone)]
pub struct ExecutorConfig {
    pub inject_strategy: InjectStrategy,
    pub clipboard_restore_delay_ms: u32,
    pub per_app: BTreeMap<String, InjectStrategy>,
}

impl Default for ExecutorConfig {
    fn default() -> Self {
        let mut per_app = BTreeMap::new();
        per_app.insert("WindowsTerminal.exe".to_string(), InjectStrategy::Clipboard);
        Self {
            inject_strategy: InjectStrategy::Auto,
            clipboard_restore_delay_ms: 200,
            per_app,
        }
    }
}

/// Kết quả trả về sau khi thực thi một hành động.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecOutcome {
    Done,
    Typed {
        utf16_len: usize,
        ime_warning: Option<String>,
    },
    Undone {
        backspaces: usize,
    },
    BlockedUipi {
        target_exe: Option<String>,
    },
    BlockedSecureDesktop,
}

struct LastTyped {
    hwnd: isize,
    utf16_len: usize,
}

/// Bộ thực thi tuần tự mọi hành động đầu vào (chuột, phím, gõ Unicode/Clipboard, mở app, hoàn tác, lặp lại).
pub struct InputExecutor<M, K, T, L, P, I> {
    mouse: M,
    kb: K,
    text: T,
    launcher: L,
    probe: P,
    ime: I,
    cfg: ExecutorConfig,
    last_action: Option<Action>,
    last_typed: Option<LastTyped>,
    ime_warned: bool,
}

impl<M, K, T, L, P, I> InputExecutor<M, K, T, L, P, I>
where
    M: MouseBackend,
    K: KeyboardBackend,
    T: TextInjector,
    L: AppLauncher,
    P: ForegroundProbe,
    I: ImeDetector,
{
    pub fn new(
        mouse: M,
        kb: K,
        text: T,
        launcher: L,
        probe: P,
        ime: I,
        cfg: ExecutorConfig,
    ) -> Self {
        Self {
            mouse,
            kb,
            text,
            launcher,
            probe,
            ime,
            cfg,
            last_action: None,
            last_typed: None,
            ime_warned: false,
        }
    }

    pub fn update_config(&mut self, cfg: ExecutorConfig) {
        self.cfg = cfg;
    }

    /// Nhả toàn bộ phím modifier khẩn cấp (lệnh `"nhả phím"` / `"release keys"`).
    pub fn release_all_modifiers(&mut self) -> Result<(), InputError> {
        self.kb.release_all_modifiers()
    }

    /// Kiểm tra điều kiện bảo mật trước khi gửi input tới cửa sổ foreground.
    fn check_foreground_allowed(&self) -> Result<crate::traits::ForegroundInfo, InputError> {
        let info = self.probe.inspect();
        if info.is_secure_desktop {
            return Err(InputError::SecureDesktop);
        }
        if info.is_elevated_above_self {
            return Err(InputError::UipiBlocked {
                target_exe: info.exe_name,
            });
        }
        Ok(info)
    }

    /// Thực thi một `Action` từ Router.
    pub fn execute(&mut self, action: &Action) -> Result<ExecOutcome, InputError> {
        // Lệnh khẩn cấp nhả phím luôn chạy ngay không cần kiểm tra UIPI.
        if matches!(
            action,
            Action::Builtin {
                name: BuiltinCmd::ReleaseKeys
            }
        ) {
            self.kb.release_all_modifiers()?;
            return Ok(ExecOutcome::Done);
        }

        if matches!(
            action,
            Action::Builtin {
                name: BuiltinCmd::ScratchThat
            }
        ) {
            return self.undo_last_dictation();
        }

        if let Action::Repeat { times } = action {
            let Some(prev) = self.last_action.clone() else {
                return Ok(ExecOutcome::Done);
            };
            for _ in 0..(*times).max(1) {
                let outcome = self.execute_inner(&prev)?;
                if matches!(
                    outcome,
                    ExecOutcome::BlockedUipi { .. } | ExecOutcome::BlockedSecureDesktop
                ) {
                    return Ok(outcome);
                }
            }
            return Ok(ExecOutcome::Done);
        }

        let outcome = self.execute_inner(action)?;
        if !matches!(
            action,
            Action::Mode { .. }
                | Action::Language { .. }
                | Action::Repeat { .. }
                | Action::Builtin { .. }
        ) {
            self.last_action = Some(action.clone());
        }
        Ok(outcome)
    }

    /// Gõ văn bản dictation (đã qua hậu xử lý) với chiến lược `auto | unicode | clipboard` + `per_app`.
    pub fn inject_dictation(&mut self, text: &str) -> Result<ExecOutcome, InputError> {
        let fg = match self.check_foreground_allowed() {
            Ok(info) => info,
            Err(InputError::SecureDesktop) => return Ok(ExecOutcome::BlockedSecureDesktop),
            Err(InputError::UipiBlocked { target_exe }) => {
                return Ok(ExecOutcome::BlockedUipi { target_exe });
            }
            Err(other) => return Err(other),
        };

        let nfc: String = text.nfc().collect();
        if nfc.is_empty() {
            return Ok(ExecOutcome::Done);
        }

        let active_ime = self.ime.detect_active_ime();
        let ime_warning = if let Some(ref ime_name) = active_ime
            && !self.ime_warned
        {
            self.ime_warned = true;
            warn!(ime = %ime_name, "Detected Vietnamese IME running; prefer clipboard fallback or switch IME to E");
            Some(ime_name.clone())
        } else {
            None
        };

        let strategy = self.resolve_inject_strategy(fg.exe_name.as_deref(), active_ime.is_some());
        debug!(?strategy, exe = ?fg.exe_name, "Injecting dictation text");

        let utf16_len = self.text.inject(
            &nfc,
            strategy,
            self.cfg.clipboard_restore_delay_ms,
            fg.window_handle,
        )?;
        self.last_typed = Some(LastTyped {
            hwnd: fg.window_handle,
            utf16_len,
        });

        Ok(ExecOutcome::Typed {
            utf16_len,
            ime_warning,
        })
    }

    /// Hoàn tác cụm dictation gần nhất bằng Backspace × số ký tự UTF-16 (chỉ khi foreground không đổi).
    pub fn undo_last_dictation(&mut self) -> Result<ExecOutcome, InputError> {
        let Some(last) = self.last_typed.take() else {
            return Ok(ExecOutcome::Undone { backspaces: 0 });
        };

        let fg = match self.check_foreground_allowed() {
            Ok(info) => info,
            Err(InputError::SecureDesktop) => return Ok(ExecOutcome::BlockedSecureDesktop),
            Err(InputError::UipiBlocked { target_exe }) => {
                return Ok(ExecOutcome::BlockedUipi { target_exe });
            }
            Err(other) => return Err(other),
        };

        if fg.window_handle != last.hwnd {
            warn!("Foreground window changed; refusing to backspace previous dictation");
            return Err(InputError::ForegroundChanged);
        }

        for _ in 0..last.utf16_len {
            self.kb.send_key(KeyCode::BACKSPACE, true, false)?;
            self.kb.send_key(KeyCode::BACKSPACE, false, false)?;
        }
        Ok(ExecOutcome::Undone {
            backspaces: last.utf16_len,
        })
    }

    fn resolve_inject_strategy(&self, exe_name: Option<&str>, ime_running: bool) -> InjectStrategy {
        if let Some(exe) = exe_name {
            for (k, &v) in &self.cfg.per_app {
                if k.eq_ignore_ascii_case(exe) {
                    return v;
                }
            }
        }
        match self.cfg.inject_strategy {
            InjectStrategy::Auto => {
                if ime_running {
                    InjectStrategy::Clipboard
                } else {
                    InjectStrategy::Unicode
                }
            }
            explicit => explicit,
        }
    }

    fn execute_inner(&mut self, action: &Action) -> Result<ExecOutcome, InputError> {
        match action {
            Action::Launch {
                target,
                args,
                working_dir,
            } => {
                self.launcher.launch(target, args, working_dir.as_deref())?;
                return Ok(ExecOutcome::Done);
            }
            Action::Delay { ms } => {
                thread::sleep(Duration::from_millis(u64::from(*ms)));
                return Ok(ExecOutcome::Done);
            }
            Action::Sequence { steps } => {
                for step in steps {
                    let outcome = self.execute_inner(step)?;
                    if matches!(
                        outcome,
                        ExecOutcome::BlockedUipi { .. } | ExecOutcome::BlockedSecureDesktop
                    ) {
                        return Ok(outcome);
                    }
                }
                return Ok(ExecOutcome::Done);
            }
            Action::Mode { .. }
            | Action::Language { .. }
            | Action::Grid { .. }
            | Action::DragMark
            | Action::DragDrop
            | Action::Repeat { .. }
            | Action::Builtin { .. } => {
                return Ok(ExecOutcome::Done);
            }
            _ => {}
        }

        // Mọi thao tác chuột/phím/gõ chữ đều phải qua kiểm tra UIPI & Secure Desktop.
        let fg = match self.check_foreground_allowed() {
            Ok(info) => info,
            Err(InputError::SecureDesktop) => return Ok(ExecOutcome::BlockedSecureDesktop),
            Err(InputError::UipiBlocked { target_exe }) => {
                return Ok(ExecOutcome::BlockedUipi { target_exe });
            }
            Err(other) => return Err(other),
        };

        match action {
            Action::Click { button, count } => {
                for i in 0..(*count).max(1) {
                    self.mouse.button(*button, true)?;
                    self.mouse.button(*button, false)?;
                    if i + 1 < *count {
                        thread::sleep(Duration::from_millis(40));
                    }
                }
            }
            Action::MouseDown { button } => {
                self.mouse.button(*button, true)?;
            }
            Action::MouseUp { button } => {
                self.mouse.button(*button, false)?;
            }
            Action::Move { x, y, relative } => {
                if *relative {
                    self.mouse.move_rel(*x, *y)?;
                } else {
                    self.mouse.move_abs_virtual(*x, *y)?;
                }
            }
            Action::Scroll { direction, amount } => {
                self.mouse.scroll(*direction, *amount)?;
            }
            Action::Key { combo, repeat } => {
                for _ in 0..(*repeat).max(1) {
                    send_combo_safely(&mut self.kb, &combo.modifiers, combo.key, false)?;
                }
            }
            Action::KeyHold { key } => {
                self.kb.send_key(*key, true, false)?;
            }
            Action::KeyRelease { key } => {
                self.kb.send_key(*key, false, false)?;
            }
            Action::Type { text } => {
                let nfc: String = text.nfc().collect();
                let strategy = self.resolve_inject_strategy(
                    fg.exe_name.as_deref(),
                    self.ime.detect_active_ime().is_some(),
                );
                let len = self.text.inject(
                    &nfc,
                    strategy,
                    self.cfg.clipboard_restore_delay_ms,
                    fg.window_handle,
                )?;
                self.last_typed = Some(LastTyped {
                    hwnd: fg.window_handle,
                    utf16_len: len,
                });
            }
            _ => {}
        }

        Ok(ExecOutcome::Done)
    }
}
