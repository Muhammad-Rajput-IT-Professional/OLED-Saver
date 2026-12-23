use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const DATA_FOLDER: &str = "OLEDSaverRust";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(rename = "TimeoutMinutes")]
    pub timeout_minutes: u32,
    #[serde(rename = "IdleMode")]
    pub idle_mode: String,
    #[serde(rename = "ScreenAction")]
    pub screen_action: String,
    #[serde(rename = "ShowNotificationBanners")]
    pub show_notification_banners: bool,
    #[serde(rename = "MinimizeFullscreenAfterBlackout")]
    pub minimize_fullscreen_after_blackout: bool,
    #[serde(rename = "WakeSensitivityPixels")]
    pub wake_sensitivity_pixels: u32,
    #[serde(rename = "StartWithWindows")]
    pub start_with_windows: bool,
    #[serde(rename = "MinimizeToTrayOnClose")]
    pub minimize_to_tray_on_close: bool,
    #[serde(rename = "HotkeyEnabled")]
    pub hotkey_enabled: bool,
    #[serde(rename = "SelectedDisplayIds")]
    pub selected_display_ids: Option<Vec<String>>,
    #[serde(rename = "TeamsDetectionEnabled")]
    pub teams_detection_enabled: bool,
    #[serde(rename = "TeamsPreventStatuses")]
    pub teams_prevent_statuses: Vec<String>,
    #[serde(rename = "MediaPlaybackDetectionEnabled")]
    pub media_playback_detection_enabled: bool,
    #[serde(rename = "DiagnosticsEnabled")]
    pub diagnostics_enabled: bool,
    #[serde(rename = "Theme")]
    pub theme: String,
    #[serde(rename = "AcrylicEnabled")]
    pub acrylic_enabled: bool,
    #[serde(rename = "AcrylicTintOpacity")]
    pub acrylic_tint_opacity: u8,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            timeout_minutes: 5,
            idle_mode: "KeyboardOnly".into(),
            screen_action: "BlackoutOverlay".into(),
            show_notification_banners: true,
            minimize_fullscreen_after_blackout: true,
            wake_sensitivity_pixels: 10,
            start_with_windows: false,
            minimize_to_tray_on_close: true,
            hotkey_enabled: true,
            selected_display_ids: None,
            teams_detection_enabled: true,
            teams_prevent_statuses: vec!["InACall".into(), "Presenting".into(), "Busy".into()],
            media_playback_detection_enabled: true,
            diagnostics_enabled: false,
            theme: "Dark".into(),
            acrylic_enabled: false,
            acrylic_tint_opacity: 60,
        }
    }
}

impl AppSettings {
    pub fn load() -> io::Result<Self> {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))?;
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
        Self::load_from(&local, roaming.as_deref())
    }

    pub fn load_from(local_app_data: &Path, roaming_app_data: Option<&Path>) -> io::Result<Self> {
        let local_path = local_app_data.join(DATA_FOLDER).join("settings.json");
        if !local_path.exists() {
            let legacy_local = local_app_data.join("OLEDSaver").join("settings.json");
            let legacy_roaming =
                roaming_app_data.map(|path| path.join("OLEDSaver").join("settings.json"));
            let source = if legacy_local.exists() {
                Some(legacy_local)
            } else {
                legacy_roaming.filter(|path| path.exists())
            };
            let Some(source) = source else {
                return Ok(Self::default());
            };

            fs::create_dir_all(local_path.parent().expect("settings path has a parent"))?;
            fs::copy(source, &local_path)?;
        }

        let text = fs::read_to_string(local_path)?;
        let json = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut settings: Self = serde_json::from_str(json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        settings.timeout_minutes = settings.timeout_minutes.clamp(1, 180);
        settings.wake_sensitivity_pixels = settings.wake_sensitivity_pixels.clamp(4, 25);
        settings.acrylic_tint_opacity = settings.acrylic_tint_opacity.min(100);
        if !matches!(settings.theme.as_str(), "Dark" | "Light" | "System") {
            settings.theme = "System".into();
        }
        Ok(settings)
    }

    pub fn save_to(&self, local_app_data: &Path) -> io::Result<()> {
        let folder = local_app_data.join(DATA_FOLDER);
        fs::create_dir_all(&folder)?;
        let path = folder.join("settings.json");
        let temporary = folder.join("settings.json.tmp");
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        let mut file = File::create(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        replace_file(&temporary, &path)
    }
}

fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos();
            let path = std::env::temp_dir().join(format!("oled-saver-settings-{nonce}"));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_match_existing_application() {
        let settings = AppSettings::default();
        assert_eq!(settings.timeout_minutes, 5);
        assert_eq!(settings.idle_mode, "KeyboardOnly");
        assert_eq!(settings.screen_action, "BlackoutOverlay");
        assert_eq!(
            settings.teams_prevent_statuses,
            ["InACall", "Presenting", "Busy"]
        );
        assert_eq!(settings.selected_display_ids, None);
        assert!(!settings.diagnostics_enabled);
    }

    #[test]
    fn migrates_roaming_settings_without_modifying_them() {
        let temp = TestDirectory::new();
        let local = temp.0.join("local");
        let roaming = temp.0.join("roaming");
        let old_file = roaming.join("OLEDSaver").join("settings.json");
        fs::create_dir_all(old_file.parent().unwrap()).unwrap();
        fs::write(
            &old_file,
            r#"{"TimeoutMinutes":17,"HotkeyEnabled":false,"TeamsPreventStatuses":[]}"#,
        )
        .unwrap();

        let loaded = AppSettings::load_from(&local, Some(&roaming)).unwrap();
        assert_eq!(loaded.timeout_minutes, 17);
        assert!(loaded.show_notification_banners);
        assert!(loaded.minimize_fullscreen_after_blackout);
        assert!(!loaded.hotkey_enabled);
        assert!(loaded.teams_prevent_statuses.is_empty());
        assert_eq!(
            fs::read_to_string(&old_file).unwrap(),
            r#"{"TimeoutMinutes":17,"HotkeyEnabled":false,"TeamsPreventStatuses":[]}"#
        );
        assert!(local.join(DATA_FOLDER).join("settings.json").exists());
    }

    #[test]
    fn loads_legacy_utf8_bom_settings() {
        let temp = TestDirectory::new();
        let folder = temp.0.join("local").join("OLEDSaver");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("settings.json"),
            "\u{feff}{\"TimeoutMinutes\":17,\"TeamsDetectionEnabled\":false}",
        )
        .unwrap();

        let loaded = AppSettings::load_from(&temp.0.join("local"), None).unwrap();
        assert_eq!(loaded.timeout_minutes, 17);
        assert!(!loaded.teams_detection_enabled);
    }

    #[test]
    fn local_settings_round_trip_all_modes_and_display_selection() {
        let temp = TestDirectory::new();
        let local = temp.0.join("local");
        let settings = AppSettings {
            timeout_minutes: 42,
            idle_mode: "KeyboardAndMouse".into(),
            screen_action: "HardwarePowerOff".into(),
            selected_display_ids: Some(vec![r"\\.\DISPLAY2".into()]),
            diagnostics_enabled: true,
            show_notification_banners: false,
            minimize_fullscreen_after_blackout: false,
            theme: "Light".into(),
            acrylic_enabled: true,
            acrylic_tint_opacity: 72,
            ..AppSettings::default()
        };

        settings.save_to(&local).unwrap();
        let updated = AppSettings {
            timeout_minutes: 43,
            ..settings.clone()
        };
        updated.save_to(&local).unwrap();
        let loaded = AppSettings::load_from(&local, None).unwrap();
        assert_eq!(loaded, updated);
    }

    #[test]
    fn invalid_settings_are_reported_instead_of_silently_reset() {
        let temp = TestDirectory::new();
        let path = temp.0.join("local").join(DATA_FOLDER);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("settings.json"), "{ invalid").unwrap();

        assert_eq!(
            AppSettings::load_from(&temp.0.join("local"), None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn legacy_local_preferences_are_copied_once_and_saved_independently() {
        let temp = TestDirectory::new();
        let local = temp.0.join("local");
        let legacy = local.join("OLEDSaver").join("settings.json");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let original = r#"{"TimeoutMinutes":17,"HotkeyEnabled":false}"#;
        fs::write(&legacy, original).unwrap();
        let mut settings = AppSettings::load_from(&local, None).unwrap();
        assert_eq!(settings.timeout_minutes, 17);
        settings.timeout_minutes = 42;
        settings.save_to(&local).unwrap();
        assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
        fs::write(&legacy, r#"{"TimeoutMinutes":3}"#).unwrap();
        assert_eq!(
            AppSettings::load_from(&local, None)
                .unwrap()
                .timeout_minutes,
            42
        );
    }
}
