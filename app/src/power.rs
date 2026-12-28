//! Quản lý tiết kiệm năng lượng EcoQoS (`ProcessPowerThrottling`) khi Vocalis ở trạng thái `Sleeping` lâu.
//! Tự động tắt EcoQoS ngay lập tức khi người dùng đánh thức để không ảnh hưởng độ trễ lệnh.

#[cfg(windows)]
pub fn set_eco_qos(enabled: bool) {
    use std::ffi::c_void;
    use std::mem::size_of;

    use tracing::debug;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        ProcessPowerThrottling, SetProcessInformation,
    };

    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enabled {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };

    // SAFETY: `state` là struct hợp lệ theo phiên bản `PROCESS_POWER_THROTTLING_CURRENT_VERSION`,
    // truyền con trỏ cùng kích thước chính xác cho chính tiến trình hiện tại.
    let res = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&raw const state).cast::<c_void>(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };
    debug!(enabled, ok = res.is_ok(), "Updated Windows EcoQoS state");
}

#[cfg(not(windows))]
pub fn set_eco_qos(_enabled: bool) {}
