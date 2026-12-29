use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, S_FALSE};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};

const MIN_AUDIBLE_PEAK: f32 = 0.0001;
const PLAYBACK_CONFIRMATION: Duration = Duration::from_secs(5);
const PLAYBACK_SILENCE_GRACE: Duration = Duration::from_secs(2);
const LOG_TAIL_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActivitySnapshot {
    pub teams_running: bool,
    pub teams_statuses: Vec<String>,
    pub teams_in_call: bool,
    pub media_source: Option<String>,
}

#[derive(Default)]
pub struct MediaTracker {
    candidates: HashMap<u32, PlaybackCandidate>,
}

struct PlaybackCandidate {
    first_audible: Instant,
    last_audible: Instant,
    source: String,
    confirmed: bool,
}

struct AudioSession {
    process_id: u32,
    peak: Option<f32>,
}

pub fn poll_activity(
    media_tracker: &mut MediaTracker,
    teams_enabled: bool,
    media_enabled: bool,
) -> ActivitySnapshot {
    if !teams_enabled && !media_enabled {
        return ActivitySnapshot::default();
    }
    let processes = process_names();
    let teams_running = teams_enabled
        && processes
            .values()
            .any(|name| matches!(name.as_str(), "ms-teams" | "teams"));
    let mut teams_statuses = if !teams_enabled {
        Vec::new()
    } else if teams_running {
        parse_teams_statuses()
    } else {
        vec!["Offline".into()]
    };
    let teams_in_call = teams_running
        && (has_active_teams_meeting_window(&processes)
            || capture_sessions().iter().any(|session| {
                processes
                    .get(&session.process_id)
                    .is_some_and(|name| matches!(name.as_str(), "ms-teams" | "teams"))
            }));
    if teams_in_call && !teams_statuses.iter().any(|status| status == "InACall") {
        teams_statuses.push("InACall".into());
    }
    sort_statuses(&mut teams_statuses);
    let media_source = if media_enabled {
        media_tracker.update(&playback_sessions(), &processes)
    } else {
        media_tracker.candidates.clear();
        None
    };

    ActivitySnapshot {
        teams_running,
        teams_statuses,
        teams_in_call,
        media_source,
    }
}

impl MediaTracker {
    fn update(
        &mut self,
        sessions: &[AudioSession],
        processes: &HashMap<u32, String>,
    ) -> Option<String> {
        self.update_at(sessions, processes, Instant::now())
    }

    fn update_at(
        &mut self,
        sessions: &[AudioSession],
        processes: &HashMap<u32, String>,
        now: Instant,
    ) -> Option<String> {
        let mut observed = HashMap::new();

        for session in sessions {
            let Some(source) = processes
                .get(&session.process_id)
                .and_then(|name| recognized_media_source(name))
            else {
                continue;
            };
            let audible = session.peak.is_some_and(|peak| peak > MIN_AUDIBLE_PEAK);
            let entry = observed
                .entry(session.process_id)
                .or_insert((source, false));
            entry.1 |= audible;
        }
        self.candidates.retain(|process_id, candidate| {
            observed.contains_key(process_id)
                && now.duration_since(candidate.last_audible) <= PLAYBACK_SILENCE_GRACE
        });
        for (process_id, (source, audible)) in observed {
            if !audible {
                if self
                    .candidates
                    .get(&process_id)
                    .is_some_and(|candidate| !candidate.confirmed)
                {
                    self.candidates.remove(&process_id);
                }
                continue;
            }
            let candidate =
                self.candidates
                    .entry(process_id)
                    .or_insert_with(|| PlaybackCandidate {
                        first_audible: now,
                        last_audible: now,
                        source: source.to_owned(),
                        confirmed: false,
                    });
            candidate.last_audible = now;
            candidate.confirmed |=
                now.duration_since(candidate.first_audible) >= PLAYBACK_CONFIRMATION;
        }

        self.candidates
            .iter()
            .filter(|(_, candidate)| candidate.confirmed)
            .min_by_key(|(process_id, _)| **process_id)
            .map(|(_, candidate)| candidate.source.clone())
    }
}

fn application_audio_session(
    process_id: u32,
    peak: Option<f32>,
    system_sounds_result: HRESULT,
) -> Option<AudioSession> {
    (process_id != 0 && system_sounds_result == S_FALSE)
        .then_some(AudioSession { process_id, peak })
}

fn device_enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

// Calls often use a headset or webcam mic that is not the Windows default.
fn capture_sessions() -> Vec<AudioSession> {
    unsafe {
        let Ok(devices) = device_enumerator()
            .and_then(|enumerator| enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE))
        else {
            return Vec::new();
        };
        (0..devices.GetCount().unwrap_or_default())
            .filter_map(|index| devices.Item(index).ok())
            .flat_map(|device| device_sessions(&device, false))
            .collect()
    }
}

fn playback_sessions() -> Vec<AudioSession> {
    unsafe {
        let Ok(enumerator) = device_enumerator() else {
            return Vec::new();
        };
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
            .map(|device| device_sessions(&device, true))
            .unwrap_or_default()
    }
}

fn device_sessions(device: &IMMDevice, inspect_peak: bool) -> Vec<AudioSession> {
    unsafe {
        let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return Vec::new();
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            return Vec::new();
        };
        let Ok(count) = sessions.GetCount() else {
            return Vec::new();
        };
        let mut active = Vec::new();
        for index in 0..count {
            let Ok(control) = sessions.GetSession(index) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if control2.GetState().ok() != Some(AudioSessionStateActive) {
                continue;
            }
            let Ok(process_id) = control2.GetProcessId() else {
                continue;
            };
            if process_id == 0 {
                continue;
            }
            let peak = if inspect_peak {
                control
                    .cast::<IAudioMeterInformation>()
                    .and_then(|meter| meter.GetPeakValue())
                    .ok()
            } else {
                None
            };
            if inspect_peak {
                if let Some(session) =
                    application_audio_session(process_id, peak, control2.IsSystemSoundsSession())
                {
                    active.push(session);
                }
            } else {
                active.push(AudioSession { process_id, peak });
            }
        }
        active
    }
}

pub fn process_names() -> HashMap<u32, String> {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return HashMap::new();
        };
        let mut names = HashMap::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|character| *character == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name =
                    normalize_process_name(&String::from_utf16_lossy(&entry.szExeFile[..end]));
                names.insert(entry.th32ProcessID, name);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        names
    }
}

fn normalize_process_name(name: &str) -> String {
    let mut name = name.to_ascii_lowercase();
    if name.ends_with(".exe") {
        name.truncate(name.len() - 4);
    }
    name
}

fn recognized_media_source(process: &str) -> Option<&'static str> {
    Some(match process {
        "chrome" => "Chrome media",
        "msedge" | "msedgewebview2" => "Edge media",
        "firefox" => "Firefox media",
        "brave" => "Brave media",
        "opera" | "opera_gx" => "Opera media",
        "vivaldi" => "Vivaldi media",
        "arc" => "Arc media",
        "waterfox" => "Waterfox media",
        "vlc" => "VLC",
        "wmplayer" => "Windows Media Player",
        "mpv" => "MPV",
        "kmplayer" => "KMPlayer",
        "gom" => "GOM Player",
        "spotify" => "Spotify",
        "foobar2000" => "Foobar2000",
        "music.ui" | "zune" => "Media Player",
        "plex" | "plexmediaplayer" => "Plex",
        "kodi" => "Kodi",
        "itunes" => "iTunes",
        "tidal" => "TIDAL",
        "deezer" => "Deezer",
        "netflix" => "Netflix",
        "primevideo" => "Prime Video",
        "hulu" => "Hulu",
        "disneyplus" => "Disney+",
        name if name.starts_with("mpc-hc") || name.starts_with("mpc-be") => "Media Player Classic",
        name if name.contains("potplayer") => "PotPlayer",
        _ => return None,
    })
}

fn parse_teams_statuses() -> Vec<String> {
    let mut modern_logs = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let logs = local.join(r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\Logs");
        if let Ok(entries) = std::fs::read_dir(logs) {
            let mut files: Vec<_> = entries
                .flatten()
                .filter(|entry| {
                    entry.file_name().to_string_lossy().starts_with("MSTeams_")
                        && entry
                            .path()
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("log"))
                })
                .collect();
            files.sort_by_key(|entry| {
                entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .unwrap_or(std::time::UNIX_EPOCH)
            });
            modern_logs.extend(files.into_iter().rev().take(2).map(|entry| entry.path()));
        }
    }

    let mut statuses = Vec::new();
    for path in modern_logs {
        if let Some(text) = read_log_tail(&path) {
            for status in parse_teams_log(&text) {
                if !statuses.contains(&status) {
                    statuses.push(status);
                }
            }
            if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
                if let Some(text) = read_log_tail(&roaming.join(r"Microsoft\Teams\logs.txt")) {
                    for status in parse_teams_log(&text) {
                        if !statuses.contains(&status) {
                            statuses.push(status);
                        }
                    }
                }
            }
        }
        if !statuses.is_empty() {
            break;
        }
    }
    if statuses.is_empty() {
        statuses.push("Available".into());
    }
    sort_statuses(&mut statuses);
    statuses
}

fn read_log_tail(path: &std::path::Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(LOG_TAIL_BYTES)))
        .ok()?;
    let mut bytes = Vec::with_capacity(length.min(LOG_TAIL_BYTES) as usize);
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn parse_teams_log(text: &str) -> Vec<String> {
    let mut global_statuses = Vec::new();
    let mut context_statuses = HashMap::new();
    let mut found_global_state = false;
    for line in text.lines().rev() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("userdataglobalstate") && !found_global_state {
            for value in availability_values(&lower) {
                if let Some(status) = normalize_presence(value) {
                    if !global_statuses.contains(&status) {
                        global_statuses.push(status);
                    }
                }
            }
            found_global_state = !global_statuses.is_empty();
        }
        if lower.contains("userpresenceaction:") {
            if let (Some(context_start), Some(availability_start)) =
                (lower.find("cloud_context:"), lower.find("availability:"))
            {
                let context_start = context_start + "cloud_context:".len();
                if context_start < availability_start {
                    let context = lower[context_start..availability_start]
                        .split(',')
                        .next()
                        .unwrap_or_default()
                        .trim();
                    if !context.is_empty() && !context_statuses.contains_key(context) {
                        if let Some(value) = availability_values(&lower[availability_start..])
                            .into_iter()
                            .next()
                        {
                            if let Some(status) = normalize_presence(value) {
                                context_statuses.insert(context.to_owned(), status);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut statuses = global_statuses;
    for status in context_statuses.into_values() {
        if !matches!(status.as_str(), "Offline" | "PresenceUnknown") && !statuses.contains(&status)
        {
            statuses.push(status);
        }
    }
    sort_statuses(&mut statuses);
    statuses
}

fn availability_values(line: &str) -> Vec<&str> {
    let mut values = Vec::new();
    let mut rest = line;
    while let Some(position) = rest.find("availability:") {
        rest = &rest[position + "availability:".len()..];
        let trimmed = rest.trim_start();
        let value = trimmed
            .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
            .next()
            .unwrap_or_default();
        if value.is_empty() {
            break;
        }
        values.push(value);
        rest = &trimmed[value.len()..];
    }
    values
}

fn normalize_presence(value: &str) -> Option<String> {
    let value = value.to_ascii_lowercase();
    let status = if matches!(
        value.as_str(),
        "inmeeting" | "inacall" | "incall" | "in_a_meeting" | "in_a_call" | "onacal" | "onacall"
    ) {
        "InACall"
    } else if value.contains("present") {
        "Presenting"
    } else if value.contains("donotdisturb")
        || value.contains("dnd")
        || value.contains("outofoffice")
        || value.contains("oof")
        || value.contains("focusing")
    {
        "DoNotDisturb"
    } else if value.contains("busy") {
        "Busy"
    } else if value.contains("away") || value.contains("berightback") || value.contains("idle") {
        "Away"
    } else if value.contains("available") || value.contains("active") {
        "Available"
    } else if value.contains("offline") || value.contains("presenceunknown") {
        return None;
    } else {
        return None;
    };
    Some(status.into())
}

struct MeetingSearch {
    process_ids: HashSet<u32>,
    found: bool,
}

fn has_active_teams_meeting_window(processes: &HashMap<u32, String>) -> bool {
    let process_ids = processes
        .iter()
        .filter_map(|(&pid, name)| matches!(name.as_str(), "ms-teams" | "teams").then_some(pid))
        .collect::<HashSet<_>>();
    if process_ids.is_empty() {
        return false;
    }
    let mut search = MeetingSearch {
        process_ids,
        found: false,
    };
    unsafe {
        let _ = EnumWindows(
            Some(check_meeting_window),
            LPARAM((&mut search as *mut MeetingSearch) as isize),
        );
    }
    search.found
}

unsafe extern "system" fn check_meeting_window(hwnd: HWND, parameter: LPARAM) -> BOOL {
    let search = &mut *(parameter.0 as *mut MeetingSearch);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut process_id = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    if !search.process_ids.contains(&process_id) {
        return BOOL(1);
    }
    let mut title = [0u16; 512];
    let length = GetWindowTextW(hwnd, &mut title);
    if length <= 0 {
        return BOOL(1);
    }
    let title = String::from_utf16_lossy(&title[..length as usize]).to_ascii_lowercase();
    search.found = title.ends_with(", meeting")
        || title.ends_with(", call")
        || title.contains(" | microsoft teams, meeting")
        || title.contains(" | microsoft teams, call")
        || title == "microsoft teams call";
    BOOL((!search.found) as i32)
}

fn sort_statuses(statuses: &mut [String]) {
    statuses.sort_by_key(|status| {
        std::cmp::Reverse(match status.as_str() {
            "InACall" => 100,
            "Presenting" => 90,
            "DoNotDisturb" => 80,
            "Busy" => 70,
            "Away" => 60,
            "Available" => 50,
            "Offline" => 10,
            _ => 0,
        })
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_executable_names_match_teams_and_media_detectors() {
        for executable in ["ms-teams.exe", "Teams.EXE"] {
            let name = super::normalize_process_name(executable);
            assert!(matches!(name.as_str(), "ms-teams" | "teams"));
        }
        for executable in ["chrome.exe", "VLC.EXE", "PotPlayerMini64.exe"] {
            assert!(
                super::recognized_media_source(&super::normalize_process_name(executable))
                    .is_some()
            );
        }
    }

    use super::*;

    fn firefox_process() -> HashMap<u32, String> {
        HashMap::from([(7, normalize_process_name("firefox.exe"))])
    }

    fn firefox_audio(peak: f32) -> [AudioSession; 1] {
        [application_audio_session(7, Some(peak), S_FALSE).unwrap()]
    }

    #[test]
    fn normal_application_audio_is_eligible_but_system_sounds_and_errors_are_not() {
        assert!(application_audio_session(7, Some(0.5), HRESULT(0)).is_none());
        assert!(application_audio_session(7, Some(0.5), HRESULT(0x80004005u32 as i32)).is_none());
        assert!(application_audio_session(0, Some(0.5), S_FALSE).is_none());
        let sessions = firefox_audio(0.5);
        let mut tracker = MediaTracker::default();
        let start = Instant::now();
        for seconds in 0..=5 {
            let detected = tracker.update_at(
                &sessions,
                &firefox_process(),
                start + Duration::from_secs(seconds),
            );
            assert_eq!(
                detected.as_deref(),
                (seconds == 5).then_some("Firefox media")
            );
        }
    }

    #[test]
    fn media_requires_five_continuous_seconds_before_pausing() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        for milliseconds in [0, 1000, 2000, 3000, 4000, 4999] {
            assert_eq!(
                tracker.update_at(
                    &firefox_audio(0.5),
                    &firefox_process(),
                    start + Duration::from_millis(milliseconds),
                ),
                None
            );
        }
        assert_eq!(
            tracker
                .update_at(
                    &firefox_audio(0.5),
                    &firefox_process(),
                    start + Duration::from_secs(5),
                )
                .as_deref(),
            Some("Firefox media")
        );
    }

    #[test]
    fn repeated_short_notifications_never_accumulate_into_confirmed_playback() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        for seconds in 0..20 {
            let peak = if seconds % 2 == 0 { 0.5 } else { 0.0 };
            assert_eq!(
                tracker.update_at(
                    &firefox_audio(peak),
                    &firefox_process(),
                    start + Duration::from_secs(seconds),
                ),
                None
            );
        }
    }

    #[test]
    fn only_confirmed_playback_gets_the_short_silence_grace() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        for seconds in 0..=5 {
            tracker.update_at(
                &firefox_audio(0.5),
                &firefox_process(),
                start + Duration::from_secs(seconds),
            );
        }
        for seconds in [6, 7] {
            assert_eq!(
                tracker
                    .update_at(
                        &firefox_audio(0.0),
                        &firefox_process(),
                        start + Duration::from_secs(seconds),
                    )
                    .as_deref(),
                Some("Firefox media")
            );
        }
        assert_eq!(
            tracker.update_at(
                &firefox_audio(0.0),
                &firefox_process(),
                start + Duration::from_secs(8),
            ),
            None
        );
        assert_eq!(
            tracker.update_at(
                &firefox_audio(0.5),
                &firefox_process(),
                start + Duration::from_secs(9),
            ),
            None
        );
    }

    #[test]
    fn stopping_the_audio_session_clears_confirmed_playback_immediately() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        for seconds in 0..=5 {
            tracker.update_at(
                &firefox_audio(0.5),
                &firefox_process(),
                start + Duration::from_secs(seconds),
            );
        }
        assert_eq!(
            tracker.update_at(&[], &firefox_process(), start + Duration::from_secs(6)),
            None
        );
    }

    #[test]
    fn silent_sessions_do_not_cancel_audible_sessions_from_the_same_browser_process() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        for seconds in 0..=5 {
            let [audible] = firefox_audio(0.5);
            let [silent] = firefox_audio(0.0);
            let mut sessions = [audible, silent];
            if seconds % 2 == 1 {
                sessions.reverse();
            }
            let detected = tracker.update_at(
                &sessions,
                &firefox_process(),
                start + Duration::from_secs(seconds),
            );
            assert_eq!(
                detected.as_deref(),
                (seconds == 5).then_some("Firefox media")
            );
        }
    }

    #[test]
    fn a_gap_in_observations_cannot_confirm_a_brief_sound() {
        let start = Instant::now();
        let mut tracker = MediaTracker::default();
        assert_eq!(
            tracker.update_at(&firefox_audio(0.5), &firefox_process(), start),
            None
        );
        assert_eq!(
            tracker.update_at(
                &firefox_audio(0.5),
                &firefox_process(),
                start + Duration::from_secs(6),
            ),
            None
        );
    }

    #[test]
    fn teams_log_parser_normalizes_and_prioritizes_presence() {
        let text = concat!(
            "UserPresenceAction: cloud_context: work, availability: PresenceBusy\n",
            "UserDataGlobalState availability: DoNotDisturb availability: PresencePresenting\n",
            "UserPresenceAction: availability: PresenceUnknown\n"
        );
        assert_eq!(
            parse_teams_log(text),
            ["Presenting", "DoNotDisturb", "Busy"]
        );
    }

    #[test]
    fn teams_log_parser_uses_latest_presence_per_context() {
        let text = concat!(
            "UserPresenceAction: cloud_context: work, availability: PresenceBusy\n",
            "UserPresenceAction: cloud_context: personal, availability: PresenceAway\n",
            "UserPresenceAction: cloud_context: work, availability: PresenceAvailable\n"
        );
        assert_eq!(parse_teams_log(text), ["Away", "Available"]);
    }

    #[test]
    fn media_detection_excludes_unrecognized_processes() {
        assert_eq!(recognized_media_source("vlc"), Some("VLC"));
        assert_eq!(recognized_media_source("chrome"), Some("Chrome media"));
        assert_eq!(recognized_media_source("devenv"), None);
    }
}
