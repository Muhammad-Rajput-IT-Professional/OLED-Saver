use std::collections::HashMap;
use std::mem::size_of;
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};

pub struct DisplayName {
    pub name: String,
    pub internal: bool,
}

fn text(value: &[u16]) -> String {
    let end = value
        .iter()
        .position(|value| *value == 0)
        .unwrap_or(value.len());
    String::from_utf16_lossy(&value[..end]).trim().to_owned()
}

pub fn active_display_names() -> HashMap<String, DisplayName> {
    let mut names = HashMap::new();
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0, 0);
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
                != ERROR_SUCCESS
            {
                break;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            let result = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            );
            if result == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            if result != ERROR_SUCCESS {
                break;
            }
            for path in paths.into_iter().take(path_count as usize) {
                let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: path.sourceInfo.adapterId,
                        id: path.sourceInfo.id,
                    },
                    ..Default::default()
                };
                let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                        size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                        adapterId: path.targetInfo.adapterId,
                        id: path.targetInfo.id,
                    },
                    ..Default::default()
                };
                if DisplayConfigGetDeviceInfo(&mut source.header) != 0
                    || DisplayConfigGetDeviceInfo(&mut target.header) != 0
                {
                    continue;
                }
                let id = text(&source.viewGdiDeviceName);
                let name = text(&target.monitorFriendlyDeviceName);
                let internal = matches!(
                    target.outputTechnology,
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
                        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
                );
                if !name.is_empty() {
                    names.entry(id).or_insert(DisplayName { name, internal });
                }
            }
        }
        break;
    }
    names
}

pub fn fallback_name(id: &str) -> String {
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    if unsafe { EnumDisplayDevicesW(PCWSTR(wide.as_ptr()), 0, &mut device, 0).as_bool() } {
        let name = text(&device.DeviceString);
        if !name.is_empty() {
            return name;
        }
    }
    id.to_owned()
}

pub fn label(name: &str, primary: bool, internal: bool, width: i32, height: i32) -> String {
    let location = if internal { "Built-in" } else { "External" };
    let roles = if primary {
        format!("Primary, {location}")
    } else {
        location.to_owned()
    };
    format!("{name} [{roles}]  -  {width} x {height}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_labels_keep_friendly_names_and_distinguish_primary_and_internal() {
        assert_eq!(
            label("Surface Panel Driver", false, true, 2496, 1664),
            "Surface Panel Driver [Built-in]  -  2496 x 1664"
        );
        assert_eq!(
            label("AUS2723", true, false, 2560, 1440),
            "AUS2723 [Primary, External]  -  2560 x 1440"
        );
    }
}
