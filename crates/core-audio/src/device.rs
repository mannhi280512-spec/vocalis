use core_common::AudioDeviceInfo;
use cpal::traits::{DeviceTrait, HostTrait};

use crate::error::AudioError;

/// Trait trừu tượng liệt kê thiết bị thu âm theo ADR-04.
pub trait DeviceEnumerator: Send + Sync {
    fn list_input_devices(&self) -> Result<Vec<AudioDeviceInfo>, AudioError>;
    fn default_input_device(&self) -> Result<Option<AudioDeviceInfo>, AudioError>;
}

/// Hiện thực liệt kê thiết bị thu âm bằng `cpal` (WASAPI trên Windows).
#[derive(Debug, Default, Clone, Copy)]
pub struct CpalDeviceEnumerator;

impl DeviceEnumerator for CpalDeviceEnumerator {
    fn list_input_devices(&self) -> Result<Vec<AudioDeviceInfo>, AudioError> {
        let host = cpal::default_host();
        let default_id = host
            .default_input_device()
            .and_then(|d| d.id().ok())
            .map(|id| id.to_string());

        let devices = host
            .input_devices()
            .map_err(|e| AudioError::Stream(e.to_string()))?;

        let mut list = Vec::new();
        for dev in devices {
            let Ok(id_obj) = dev.id() else {
                continue;
            };
            let id = id_obj.to_string();
            let name = dev
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|_| dev.to_string());
            let is_default = default_id.as_deref() == Some(id.as_str());
            list.push(AudioDeviceInfo {
                id,
                name,
                is_default,
            });
        }
        Ok(list)
    }

    fn default_input_device(&self) -> Result<Option<AudioDeviceInfo>, AudioError> {
        let host = cpal::default_host();
        let Some(dev) = host.default_input_device() else {
            return Ok(None);
        };
        let id = dev
            .id()
            .map_err(|e| AudioError::DeviceUnavailable(e.to_string()))?
            .to_string();
        let name = dev
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| dev.to_string());
        Ok(Some(AudioDeviceInfo {
            id,
            name,
            is_default: true,
        }))
    }
}

/// Tìm `cpal::Device` theo `device_id` ưu tiên; nếu rỗng hoặc không thấy và `fallback_to_default = true`
/// thì chọn thiết bị mặc định hệ thống.
pub(crate) fn select_cpal_input_device(
    device_id: &str,
    fallback_to_default: bool,
) -> Result<(cpal::Device, String), AudioError> {
    let host = cpal::default_host();

    if !device_id.is_empty()
        && let Ok(devices) = host.input_devices()
    {
        for dev in devices {
            if let Ok(id) = dev.id()
                && id.to_string() == device_id
            {
                let name = dev
                    .description()
                    .map(|d| d.name().to_string())
                    .unwrap_or_else(|_| dev.to_string());
                return Ok((dev, name));
            }
        }
        if !fallback_to_default {
            return Err(AudioError::DeviceUnavailable(format!(
                "Không tìm thấy thiết bị có id '{device_id}'"
            )));
        }
    }

    let dev = host
        .default_input_device()
        .ok_or_else(|| AudioError::DeviceUnavailable("Không có micro mặc định".to_string()))?;
    let name = dev
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| dev.to_string());
    Ok((dev, name))
}
