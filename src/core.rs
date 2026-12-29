use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawMouseInput {
    pub flags: u16,
    pub button_flags: u16,
    pub delta_x: i32,
    pub delta_y: i32,
}

impl RawMouseInput {
    pub fn is_absolute(self) -> bool {
        self.flags & 0x0001 != 0
    }

    pub fn virtual_desktop(self) -> bool {
        self.flags & 0x0002 != 0
    }

    pub fn attributes_changed(self) -> bool {
        self.flags & 0x0004 != 0
    }

    pub fn has_button_or_wheel(self) -> bool {
        self.button_flags & 0x0d55 != 0
    }
}

pub fn parse_raw_keyboard_make(body: &[u8]) -> Option<bool> {
    let flags = u16::from_le_bytes(body.get(2..4)?.try_into().ok()?);
    Some(flags & 0x0001 == 0)
}

pub fn parse_raw_mouse(body: &[u8]) -> Option<RawMouseInput> {
    if body.len() < 24 {
        return None;
    }
    Some(RawMouseInput {
        flags: u16::from_le_bytes(body.get(0..2)?.try_into().ok()?),
        button_flags: u16::from_le_bytes(body.get(4..6)?.try_into().ok()?),
        delta_x: i32::from_le_bytes(body.get(12..16)?.try_into().ok()?),
        delta_y: i32::from_le_bytes(body.get(16..20)?.try_into().ok()?),
    })
}

pub fn controller_has_input(
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
) -> bool {
    let outside_deadzone = |x: i16, y: i16, deadzone: i32| {
        let x = x as i64;
        let y = y as i64;
        x * x + y * y > (deadzone as i64) * (deadzone as i64)
    };
    buttons & 0xf3ff != 0
        || left_trigger > 30
        || right_trigger > 30
        || outside_deadzone(left_x, left_y, 7_849)
        || outside_deadzone(right_x, right_y, 8_689)
}

/// Filters the session-wide last-input tick down to sustained use. A lone periodic
/// event (keep-awake tools send them) must not hold off the blackout.
#[derive(Default)]
pub struct SessionActivity {
    last_seen: u32,
    confirmed: u32,
}

impl SessionActivity {
    pub fn observe(&mut self, input_tick: u32) -> u32 {
        if input_tick != self.last_seen {
            if input_tick.wrapping_sub(self.last_seen) <= 10_000 {
                self.confirmed = input_tick;
            }
            self.last_seen = input_tick;
        }
        self.confirmed
    }
}

pub fn inactivity_ms(
    now: u32,
    keyboard_tick: u32,
    mouse_tick: u32,
    include_mouse: bool,
    controller_tick: Option<u32>,
    session_input_tick: u32,
) -> u32 {
    let mut idle = now.wrapping_sub(keyboard_tick);
    if include_mouse {
        // Raw input misses elevated windows; the session tick sees them but not the device type.
        idle = idle
            .min(now.wrapping_sub(mouse_tick))
            .min(now.wrapping_sub(session_input_tick));
    }
    if let Some(tick) = controller_tick {
        idle = idle.min(now.wrapping_sub(tick));
    }
    idle
}

impl ScreenRect {
    pub fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub fn intersects(self, other: Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
}

pub fn is_notification_popup(
    class: &str,
    style: u32,
    extended_style: u32,
    bounds: ScreenRect,
    display: ScreenRect,
) -> bool {
    let popup = style & 0x8000_0000 != 0;
    let framed = style & 0x00cc_0000 != 0;
    let topmost_tool = extended_style & 0x88 == 0x88;
    let notification_class = class.to_ascii_lowercase();
    let notification_class = notification_class.contains("notification")
        || notification_class.contains("toast")
        || matches!(
            class,
            "TeamsWebView" | "Chrome_WidgetWin_1" | "Net UI Tool Window"
        );
    notification_class
        && !matches!(
            class,
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "#32768"
                | "tooltips_class32"
                | "TaskListThumbnailWnd"
                | "MultitaskingViewFrame"
                | "Windows.UI.Core.CoreWindow"
        )
        && popup
        && !framed
        && topmost_tool
        && bounds.width() > 0
        && bounds.height() > 0
        && i64::from(bounds.width()) * 4 <= i64::from(display.width()) * 3
        && i64::from(bounds.height()) * 3 <= i64::from(display.height()) * 2
        && bounds.intersects(display)
}

pub struct BlackoutZOrder {
    pub pending: Vec<(isize, ScreenRect)>,
    pub obscured: bool,
    pub banners: Vec<isize>,
}

impl BlackoutZOrder {
    pub fn observe(&mut self, handle: isize, bounds: Option<ScreenRect>, banner: bool) -> bool {
        if let Some(index) = self.pending.iter().position(|(id, _)| *id == handle) {
            self.pending.swap_remove(index);
        } else if bounds.is_some_and(|bounds| {
            self.pending
                .iter()
                .any(|(_, panel)| panel.intersects(bounds))
        }) {
            if banner {
                self.banners.push(handle);
            } else {
                self.obscured = true;
            }
        }
        !self.pending.is_empty()
    }
}

pub fn effective_display_selection<'a>(
    connected: &'a [(String, ScreenRect)],
    saved_ids: Option<&[String]>,
) -> Vec<&'a (String, ScreenRect)> {
    let Some(saved_ids) = saved_ids else {
        return connected.iter().collect();
    };
    let selected: HashSet<String> = saved_ids.iter().map(|id| id.to_lowercase()).collect();
    let matches: Vec<_> = connected
        .iter()
        .filter(|(id, _)| selected.contains(&id.to_lowercase()))
        .collect();

    if matches.is_empty() {
        connected.iter().collect()
    } else {
        matches
    }
}

pub fn split_panel_bounds(bounds: ScreenRect) -> [ScreenRect; 2] {
    let middle = bounds.top.saturating_add(bounds.height() / 2);
    [
        ScreenRect {
            bottom: middle,
            ..bounds
        },
        ScreenRect {
            top: middle,
            ..bounds
        },
    ]
}

pub fn covers_selected_display(window: ScreenRect, displays: &[ScreenRect]) -> bool {
    displays.iter().any(|display| {
        window.left <= display.left
            && window.top <= display.top
            && window.right >= display.right
            && window.bottom >= display.bottom
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeReason {
    Escape,
    Controller,
    ConfirmedWindowsInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeDecision {
    None,
    Request(WakeReason),
    ExitUnresponsiveUi,
}

pub struct WakeGuard {
    armed: bool,
    wake_requested: bool,
    start_tick: u32,
    input_tick: u32,
    request_tick: u32,
    raw_input_tick: u32,
    expect_raw_input: bool,
    pressed_input: Vec<bool>,
}

impl Default for WakeGuard {
    fn default() -> Self {
        Self {
            armed: false,
            wake_requested: false,
            start_tick: 0,
            input_tick: 0,
            request_tick: 0,
            raw_input_tick: 0,
            expect_raw_input: false,
            pressed_input: Vec::new(),
        }
    }
}

impl WakeGuard {
    pub fn begin(
        &mut self,
        now: u32,
        input_tick: u32,
        expect_raw_input: bool,
        pressed_input: &[bool],
    ) {
        self.start_tick = now;
        self.raw_input_tick = now;
        self.input_tick = input_tick;
        self.expect_raw_input = expect_raw_input;
        self.pressed_input.clear();
        self.pressed_input.extend_from_slice(pressed_input);
        self.wake_requested = false;
        self.armed = true;
    }

    pub fn note_raw_input(&mut self, now: u32) {
        self.raw_input_tick = now;
    }

    pub fn stop(&mut self) {
        self.armed = false;
        self.pressed_input.clear();
    }

    pub fn check_polled_input(
        &mut self,
        now: u32,
        input_tick: u32,
        pressed: &[bool],
        controller_active: bool,
    ) -> WakeDecision {
        let new_press = pressed
            .iter()
            .enumerate()
            .any(|(index, down)| *down && !self.pressed_input.get(index).copied().unwrap_or(false));
        self.pressed_input.clear();
        self.pressed_input.extend_from_slice(pressed);

        let escape_down = pressed.get(0x1b).copied().unwrap_or(false);
        self.check(now, input_tick, escape_down, controller_active, new_press)
    }

    pub fn check(
        &mut self,
        now: u32,
        input_tick: u32,
        escape_down: bool,
        controller_active: bool,
        new_press: bool,
    ) -> WakeDecision {
        if !self.armed {
            return WakeDecision::None;
        }
        if self.wake_requested {
            if now.wrapping_sub(self.request_tick) >= 2_000 {
                self.armed = false;
                return WakeDecision::ExitUnresponsiveUi;
            }
            return WakeDecision::Request(WakeReason::ConfirmedWindowsInput);
        }

        let elapsed = now.wrapping_sub(self.start_tick);
        let input_age = now.wrapping_sub(input_tick);
        let baseline = self.input_tick;
        let settling = elapsed < 1_500;
        let raw_input_arriving =
            self.expect_raw_input && now.wrapping_sub(self.raw_input_tick) < 250;
        let input_changed = input_tick != 0 && input_age < now.wrapping_sub(baseline);
        let fallback_candidate =
            !settling && !raw_input_arriving && input_changed && input_age < elapsed;
        let confirmed_input = fallback_candidate && input_age <= 250 && new_press;
        self.input_tick = input_tick;

        let reason = if escape_down {
            Some(WakeReason::Escape)
        } else if !settling && controller_active {
            Some(WakeReason::Controller)
        } else if confirmed_input {
            Some(WakeReason::ConfirmedWindowsInput)
        } else {
            None
        };

        if let Some(reason) = reason {
            self.wake_requested = true;
            self.request_tick = now;
            WakeDecision::Request(reason)
        } else {
            WakeDecision::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_independent_popups_reject_shell_surfaces_and_framed_or_oversized_windows() {
        let display = ScreenRect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        let banner = ScreenRect {
            left: 2095,
            top: 1048,
            right: 2560,
            bottom: 1268,
        };
        assert!(is_notification_popup(
            "TeamsWebView",
            0x9402_0000,
            0x0020_0088,
            banner,
            display
        ));
        assert!(is_notification_popup(
            "AnotherAppNotification",
            0x9402_0000,
            0x88,
            banner,
            display
        ));
        assert!(is_notification_popup(
            "VendorToastHost",
            0x9402_0000,
            0x88,
            ScreenRect {
                left: 20,
                right: 485,
                top: 20,
                bottom: 240
            },
            display
        ));
        assert!(is_notification_popup(
            "SlidingNotification",
            0x9402_0000,
            0x88,
            ScreenRect {
                left: 2500,
                right: 2965,
                ..banner
            },
            display
        ));
        for (class, style, extended, rect) in [
            ("Shell_TrayWnd", 0x9402_0000, 0x88, banner),
            ("Shell_SecondaryTrayWnd", 0x9402_0000, 0x88, banner),
            ("#32768", 0x9402_0000, 0x88, banner),
            ("tooltips_class32", 0x9402_0000, 0x88, banner),
            ("FloatingUtilityWindow", 0x9402_0000, 0x88, banner),
            ("AnyApp", 0x14cf_0000, 0x88, banner),
            ("AnyApp", 0x9402_0000, 0x100, banner),
            ("AnyApp", 0x9402_0000, 0x88, display),
        ] {
            assert!(!is_notification_popup(
                class, style, extended, rect, display
            ));
        }
    }

    fn zorder_fixture() -> BlackoutZOrder {
        BlackoutZOrder {
            pending: vec![(
                1,
                ScreenRect {
                    left: 0,
                    top: 0,
                    right: 2560,
                    bottom: 1440,
                },
            )],
            obscured: false,
            banners: Vec::new(),
        }
    }

    #[test]
    fn taskbar_repair_preserves_allowed_banners_encountered_after_the_taskbar() {
        let mut order = zorder_fixture();
        let taskbar = ScreenRect {
            left: 0,
            top: 1380,
            right: 2560,
            bottom: 1440,
        };
        let banner = ScreenRect {
            left: 2095,
            top: 1048,
            right: 2560,
            bottom: 1268,
        };
        assert!(order.observe(2, Some(taskbar), false));
        assert!(order.observe(3, Some(banner), true));
        assert!(order.observe(4, Some(banner), true));
        assert!(!order.observe(1, None, false));
        assert!(order.obscured);
        assert_eq!(order.banners, [3, 4]);
    }

    #[test]
    fn banner_toggle_blocks_disabled_banners_without_treating_allowed_ones_as_obstructions() {
        let bounds = ScreenRect {
            left: 2095,
            top: 1048,
            right: 2560,
            bottom: 1268,
        };
        let mut enabled = zorder_fixture();
        enabled.observe(2, Some(bounds), true);
        assert!(!enabled.obscured);
        assert_eq!(enabled.banners, [2]);
        let mut disabled = zorder_fixture();
        disabled.observe(2, Some(bounds), false);
        assert!(disabled.obscured);
        assert!(disabled.banners.is_empty());
    }

    #[test]
    fn expired_banners_below_blackout_and_banners_on_unselected_screens_are_not_raised() {
        let mut order = zorder_fixture();
        let elsewhere = ScreenRect {
            left: -500,
            top: 1000,
            right: -20,
            bottom: 1200,
        };
        order.observe(2, Some(elsewhere), true);
        assert!(order.banners.is_empty());
        assert!(!order.observe(1, None, false));
        order.observe(
            3,
            Some(ScreenRect {
                left: 2095,
                top: 1048,
                right: 2560,
                bottom: 1268,
            }),
            true,
        );
        assert!(order.banners.is_empty());
        assert!(!order.obscured);
    }

    #[test]
    fn parses_raw_keyboard_and_mouse_activity_without_counting_releases() {
        let mut keyboard = [0u8; 16];
        assert_eq!(parse_raw_keyboard_make(&keyboard), Some(true));
        keyboard[2] = 1;
        assert_eq!(parse_raw_keyboard_make(&keyboard), Some(false));
        assert_eq!(parse_raw_keyboard_make(&keyboard[..3]), None);

        let mut mouse = [0u8; 24];
        mouse[4..6].copy_from_slice(&1u16.to_le_bytes());
        mouse[12..16].copy_from_slice(&(-7i32).to_le_bytes());
        mouse[16..20].copy_from_slice(&4i32.to_le_bytes());
        let parsed = parse_raw_mouse(&mouse).unwrap();
        assert_eq!((parsed.delta_x, parsed.delta_y), (-7, 4));
        assert!(parsed.has_button_or_wheel());
        assert_eq!(parse_raw_mouse(&mouse[..23]), None);
    }

    #[test]
    fn controller_activity_uses_button_trigger_and_radial_deadzone_thresholds() {
        assert!(!controller_has_input(0x0c00, 30, 30, 7_849, 0, 0, 8_689));
        assert!(controller_has_input(1, 0, 0, 0, 0, 0, 0));
        assert!(controller_has_input(0, 31, 0, 0, 0, 0, 0));
        assert!(controller_has_input(0, 0, 0, 6_000, 6_000, 0, 0));
        assert!(controller_has_input(0, 0, 0, 0, 0, 0, i16::MIN));
    }

    #[test]
    fn inactivity_respects_keyboard_mouse_mode_and_tick_rollover() {
        assert_eq!(inactivity_ms(10_000, 2_000, 9_000, false, None, 0), 8_000);
        assert_eq!(inactivity_ms(10_000, 2_000, 9_000, true, None, 0), 1_000);
        assert_eq!(inactivity_ms(10_000, 10_000, 9_000, false, None, 0), 0);
        assert_eq!(inactivity_ms(100, u32::MAX - 99, 50, false, None, 0), 200);
    }

    #[test]
    fn session_input_covers_missed_raw_input_only_when_mouse_resets_are_enabled() {
        assert_eq!(
            inactivity_ms(70_000, 1_000, 1_000, true, None, 69_000),
            1_000
        );
        assert_eq!(
            inactivity_ms(70_000, 1_000, 1_000, false, None, 69_000),
            69_000
        );
    }

    #[test]
    fn session_activity_needs_sustained_input_not_a_periodic_event() {
        let mut activity = SessionActivity::default();
        for tick in [30_000, 60_000, 90_000] {
            assert_eq!(activity.observe(tick), 0);
        }
        assert_eq!(activity.observe(92_000), 92_000);
        assert_eq!(activity.observe(92_000), 92_000);
        assert_eq!(activity.observe(120_000), 92_000);
    }

    #[test]
    fn controller_activity_resets_idle_but_neutral_connection_does_not() {
        assert_eq!(inactivity_ms(10_000, 2_000, 1_000, false, None, 0), 8_000);
        assert_eq!(
            inactivity_ms(10_000, 2_000, 1_000, false, Some(10_000), 0),
            0
        );
        assert_eq!(
            inactivity_ms(20_000, 2_000, 1_000, false, Some(10_000), 0),
            10_000
        );
        assert_eq!(
            inactivity_ms(20_000, 19_000, 1_000, false, Some(10_000), 0),
            1_000
        );
    }

    #[test]
    fn selects_all_for_missing_or_disconnected_saved_ids() {
        let displays = vec![
            (
                r"\\.\DISPLAY1".into(),
                ScreenRect {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                },
            ),
            (
                r"\\.\DISPLAY2".into(),
                ScreenRect {
                    left: 1920,
                    top: 0,
                    right: 3840,
                    bottom: 1080,
                },
            ),
        ];

        assert_eq!(effective_display_selection(&displays, None).len(), 2);
        assert_eq!(
            effective_display_selection(&displays, Some(&["disconnected".into()])).len(),
            2
        );
        let selected = effective_display_selection(&displays, Some(&[r"\\.\display2".into()]));
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].0, r"\\.\DISPLAY2");
    }

    #[test]
    fn splits_panel_without_losing_odd_pixel() {
        let panels = split_panel_bounds(ScreenRect {
            left: -10,
            top: 4,
            right: 101,
            bottom: 107,
        });

        assert_eq!(panels[0].height(), 51);
        assert_eq!(panels[1].height(), 52);
        assert_eq!(panels[0].bottom, panels[1].top);
        assert_eq!(panels[0].left, panels[1].left);
    }

    #[test]
    fn requires_window_to_cover_a_whole_display() {
        let display = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert!(covers_selected_display(display, &[display]));
        assert!(!covers_selected_display(
            ScreenRect {
                right: 1919,
                ..display
            },
            &[display]
        ));
    }

    #[test]
    fn wake_guard_requires_new_confirmed_input_and_exits_if_ui_stays_blocked() {
        let mut guard = WakeGuard::default();
        guard.begin(1_000, 900, false, &[]);
        assert_eq!(
            guard.check(2_600, 2_600, false, false, false),
            WakeDecision::None
        );
        assert_eq!(
            guard.check(2_700, 2_690, false, false, true),
            WakeDecision::Request(WakeReason::ConfirmedWindowsInput)
        );
        assert_eq!(
            guard.check(4_700, 2_690, false, false, false),
            WakeDecision::ExitUnresponsiveUi
        );
    }

    #[test]
    fn escape_and_controller_obey_their_distinct_settling_rules() {
        let mut guard = WakeGuard::default();
        guard.begin(1_000, 900, true, &[]);
        assert_eq!(
            guard.check(1_050, 900, true, false, false),
            WakeDecision::Request(WakeReason::Escape)
        );

        guard.begin(1_000, 900, true, &[]);
        assert_eq!(
            guard.check(1_200, 900, false, true, false),
            WakeDecision::None
        );
        assert_eq!(
            guard.check(2_600, 900, false, true, false),
            WakeDecision::Request(WakeReason::Controller)
        );
    }

    #[test]
    fn wake_guard_handles_tick_rollover() {
        let mut guard = WakeGuard::default();
        guard.begin(u32::MAX - 1_000, u32::MAX - 1_100, false, &[]);
        assert_eq!(
            guard.check(600, 600, false, false, true),
            WakeDecision::Request(WakeReason::ConfirmedWindowsInput)
        );
    }
}
