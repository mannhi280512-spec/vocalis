use std::mem::size_of;

use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use crate::traits::ImeDetector;
use crate::win::OwnedHandle;

const KNOWN_VI_IMES: &[&str] = &[
    "UniKeyNT.exe",
    "EVKey64.exe",
    "EVKey32.exe",
    "OpenKey.exe",
    "OpenKey64.exe",
];

#[derive(Debug, Default, Clone, Copy)]
pub struct WinImeDetector;

impl ImeDetector for WinImeDetector {
    fn detect_active_ime(&self) -> Option<String> {
        // SAFETY: Tạo snapshot danh sách tiến trình và đóng bằng `OwnedHandle`.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
        let snap = OwnedHandle::new(raw)?;

        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        // SAFETY: `entry.dwSize` đã khởi tạo đúng kích thước `PROCESSENTRY32W`.
        if unsafe { Process32FirstW(snap.0, &mut entry) }.is_err() {
            return None;
        }

        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if KNOWN_VI_IMES.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
                return Some(name);
            }
            // SAFETY: Tiếp tục duyệt tiến trình kế tiếp trên cùng snapshot hợp lệ.
            if unsafe { Process32NextW(snap.0, &mut entry) }.is_err() {
                break;
            }
        }
        None
    }
}
