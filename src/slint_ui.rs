use crate::native_app::{self, UiSnapshot};
use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
thread_local! {
    static UI: RefCell<Option<AppWindow>> = const { RefCell::new(None) };
    static PRESENTATION: RefCell<Presentation> = RefCell::new(Presentation::default());
    static PREVIOUS: RefCell<Option<UiSnapshot>> = const { RefCell::new(None) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
    static FORCE: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Default)]
struct Presentation {
    position: Option<slint::PhysicalPosition>,
    size: Option<slint::PhysicalSize>,
    maximized: bool,
    preferences: bool,
    details: bool,
    scroll_y: f32,
}

slint::slint! {
    #[edition = "1.19"]
    import { Button, CheckBox, ComboBox, LineEdit, ScrollView, Palette } from "std-widgets.slint";

    export struct UiEntry { id: int, label: string, checked: bool, enabled: bool }
    export global AppColors {
        in-out property <bool> dark: true;
        in-out property <bool> high-contrast: false;
        in-out property <color> hc-background: black;
        in-out property <color> hc-foreground: white;
        out property <color> canvas: high-contrast ? hc-background : dark ? #191b20 : #f3f5f9;
        out property <color> card: high-contrast ? hc-background : dark ? #282b32 : #ffffff;
        out property <color> card-bottom: high-contrast ? hc-background : dark ? #23262c : #f8faff;
        out property <color> text: high-contrast ? hc-foreground : dark ? #f4f6fb : #1d2739;
        out property <color> secondary: high-contrast ? hc-foreground : dark ? #abb4c6 : #5c687d;
        out property <color> border: high-contrast ? hc-foreground : dark ? #3b414d : #dce2ed;
        out property <color> accent: high-contrast ? hc-foreground : dark ? #91baff : #245cb9;
    }

    component Label inherits Text {
        color: AppColors.text;
        font-size: 14px;
        vertical-alignment: center;
        overflow: elide;
    }
    component Card inherits Rectangle {
        background: @linear-gradient(180deg, AppColors.card, AppColors.card-bottom);
        border-radius: 14px;
        border-width: 1px;
        border-color: AppColors.border;
    }
    component IconButton inherits Rectangle {
        in property <string> icon;
        in property <string> label;
        in property <bool> selected;
        callback clicked();
        width: 38px; height: 38px;
        background: touch.pressed || root.selected ? AppColors.border : AppColors.card;
        border-radius: 10px;
        border-width: focus.has-focus ? 2px : 1px;
        border-color: focus.has-focus || touch.has-hover || root.selected ? AppColors.accent : AppColors.border;
        accessible-role: button;
        accessible-label: root.label;
        accessible-action-default => { root.clicked(); }
        Text {
            text: root.icon; font-family: "Segoe Fluent Icons"; font-size: 17px;
            color: AppColors.text;
            horizontal-alignment: center; vertical-alignment: center;
            accessible-role: none;
        }
        focus := FocusScope {
            key-pressed(event) => {
                if event.text == "\n" {
                    root.clicked();
                    return accept;
                }
                if event.text == " " { return accept; }
                return reject;
            }
            key-released(event) => {
                if event.text == " " { root.clicked(); return accept; }
                return reject;
            }
        }
        touch := TouchArea { clicked => { focus.focus(); root.clicked(); } }
    }

    export component AppWindow inherits Window {
        title: "OLED Saver (Rust)";
        preferred-width: 780px; preferred-height: 820px;
        min-width: 480px; min-height: 480px;
        default-font-family: "Segoe UI";
        default-font-size: 14px;
        background: AppColors.canvas;
        in-out property <string> countdown: "--:--";
        in-out property <string> status;
        in-out property <string> activity;
        in-out property <string> update-status;
        in-out property <bool> paused;
        in-out property <string> timeout-value: "5";
        in-out property <int> theme-index: 2;
        in-out property <int> idle-index;
        in-out property <int> sensitivity-index: 1;
        in-out property <bool> startup;
        in-out property <bool> tray;
        in-out property <bool> hotkey;
        in-out property <bool> diagnostics;
        in-out property <bool> teams;
        in-out property <bool> media;
        in-out property <bool> hardware;
        in-out property <bool> notification-banners;
        in-out property <bool> minimize-fullscreen;
        in-out property <int> controllers-connected;
        in-out property <bool> controller-active;
        in-out property <bool> updating;
        in-out property <bool> downloadable;
        in-out property <[UiEntry]> displays;
        in-out property <[UiEntry]> teams-statuses;
        in-out property <bool> preferences;
        in-out property <bool> details;
        in-out property <length> scroll-y;
        callback command(int, int, string);
        public function apply-scheme(dark: bool) {
            Palette.color-scheme = dark ? ColorScheme.dark : ColorScheme.light;
        }
        ScrollView {
            content-y <=> root.scroll-y;
            VerticalLayout {
                padding: 24px; spacing: 16px;
                HorizontalLayout {
                    height: 58px; spacing: 12px;
                    VerticalLayout {
                        Label { text: "OLED Saver"; font-size: 27px; font-weight: 700; }
                        Label { text: "A little rest for your display."; color: AppColors.secondary; font-size: 12px; }
                    }
                }
                Card {
                    height: root.preferences ? 644px : 220px;
                    IconButton {
                        x: parent.width - self.width - 14px; y: 12px;
                        icon: "\u{e713}"; selected: root.preferences;
                        label: root.preferences ? "Close preferences" : "Open preferences";
                        clicked => { root.preferences = !root.preferences; }
                    }
                    VerticalLayout {
                        padding: 20px; spacing: 10px;
                        HorizontalLayout {
                            height: 20px;
                            Label { text: "DISPLAY PROTECTION"; font-size: 12px; color: AppColors.secondary; }
                            Rectangle { width: 48px; background: transparent; }
                        }
                        Label {
                            text: root.paused ? "PAUSED" : root.countdown;
                            font-size: 50px; font-weight: root.paused ? 800 : 600;
                            color: root.paused && !AppColors.high-contrast ? (AppColors.dark ? #ffad42 : #bd5700) : AppColors.text;
                            horizontal-alignment: center;
                        }
                        Label { text: root.paused ? "Resume to continue the inactivity timer." : root.status; color: AppColors.secondary; horizontal-alignment: center; }
                        HorizontalLayout {
                            spacing: 10px; height: 40px;
                            Button { text: "Blackout now"; primary: true; clicked => { root.command(1001, 0, ""); } }
                            IconButton { icon: root.paused ? "\u{e768}" : "\u{e769}"; label: root.paused ? "Resume timer" : "Pause timer"; clicked => { root.command(1002, 0, ""); } }
                            IconButton { icon: "\u{e72c}"; label: "Reset timer"; clicked => { root.command(1003, 0, ""); } }
                        }
                        if root.preferences: VerticalLayout {
                            height: 414px; spacing: 10px;
                            Rectangle { height: 1px; background: AppColors.border; }
                            Label { height: 20px; text: "Preferences"; font-weight: 600; }
                            HorizontalLayout {
                                height: 38px;
                                Label { text: "Theme"; width: 140px; }
                                ComboBox { accessible-label: "Application theme"; model: ["System", "Light", "Dark"]; current-index <=> root.theme-index; selected(_) => { root.command(1020, self.current-index, ""); } }
                            }
                            HorizontalLayout {
                                height: 38px;
                                Label { text: "Mouse wake sensitivity"; width: 170px; }
                                ComboBox { accessible-label: "Mouse wake sensitivity setting"; model: ["Sensitive (4 px)", "Balanced (10 px)", "Firm (25 px)"]; current-index <=> root.sensitivity-index; selected(_) => { root.command(1027, self.current-index, ""); } }
                            }
                            CheckBox { height: 24px; text: "Start with Windows"; checked <=> root.startup; toggled => { root.command(1023, self.checked ? 1 : 0, ""); } }
                            CheckBox { height: 24px; text: "Close to system tray"; checked <=> root.tray; toggled => { root.command(1024, self.checked ? 1 : 0, ""); } }
                            CheckBox { height: 24px; text: "Global hotkey: Ctrl+Alt+Shift+B"; checked <=> root.hotkey; toggled => { root.command(1025, self.checked ? 1 : 0, ""); } }
                            CheckBox {
                                height: 24px; text: "Show notification banners during blackout";
                                checked <=> root.notification-banners;
                                toggled => { root.command(1055, self.checked ? 1 : 0, ""); }
                            }
                            Label {
                                height: 46px; font-size: 12px; color: AppColors.secondary; wrap: word-wrap;
                                text: "For all apps, including Windows notifications. Taskbar stays black; sounds are unchanged. Overlay mode only.";
                            }
                            CheckBox {
                                height: 24px; text: "Minimize fullscreen apps after blackout";
                                checked <=> root.minimize-fullscreen;
                                toggled => { root.command(1056, self.checked ? 1 : 0, ""); }
                            }
                            Label {
                                height: 50px; font-size: 12px; color: AppColors.secondary; wrap: word-wrap;
                                text: "After 1 minute of blackout, minimize the fullscreen or borderless app on a protected display. Restore on wake. GPU savings depend on the app.";
                            }
                        }
                    }
                }
                Card {
                    height: 262px;
                    VerticalLayout {
                        padding: 18px; spacing: 12px;
                        Label { text: "Inactivity timeout"; font-weight: 600; }
                        HorizontalLayout {
                            spacing: 8px; height: 38px;
                            IconButton { icon: "\u{e738}"; label: "Decrease timeout"; clicked => { root.command(1017, 0, root.timeout-value); } }
                            LineEdit {
                                text <=> root.timeout-value;
                                horizontal-alignment: center;
                                input-type: number;
                                accessible-label: "Timeout in minutes, 1 to 180";
                                edited => { root.command(1006, 0, self.text); }
                                accepted => { root.command(1004, 0, root.timeout-value); }
                            }
                            IconButton { icon: "\u{e710}"; label: "Increase timeout"; clicked => { root.command(1018, 0, root.timeout-value); } }
                            Label { text: "minutes"; width: 54px; }
                            IconButton { icon: "\u{e73e}"; label: "Apply timeout"; clicked => { root.command(1004, 0, root.timeout-value); } }
                        }
                        HorizontalLayout {
                            spacing: 6px; height: 28px;
                            for minutes in [1, 2, 5, 10, 15, 30]: Button {
                                text: minutes + "";
                                clicked => { root.command(1200 + minutes, 0, ""); }
                            }
                        }
                        CheckBox {
                            height: 24px;
                            text: "Also reset on mouse activity";
                            checked: root.idle-index == 1;
                            toggled => { root.idle-index = self.checked ? 1 : 0; root.command(1022, root.idle-index, ""); }
                        }
                        Label {
                            height: 32px; font-size: 12px; wrap: word-wrap; color: AppColors.secondary;
                            text: root.idle-index == 1 ? "Keyboard or mouse movement, clicks and scrolling reset the timer." : "Keyboard only resets the timer. Mouse movement still wakes blackout.";
                        }
                        Label {
                            height: 24px; font-size: 12px; color: AppColors.secondary;
                            text: root.controllers-connected == 0 ? "Xbox controller: not connected" : root.controller-active ? "Xbox controller active - resetting timer" : root.controllers-connected + " Xbox controller(s) connected - idle";
                        }
                    }
                }
                Card {
                    height: (root.width < 680px ? 206px : 186px) + root.displays.length * 32px;
                    VerticalLayout {
                        padding: 18px; spacing: 8px;
                        HorizontalLayout {
                            height: 30px;
                            Label { text: "Blackout displays"; font-weight: 600; }
                            IconButton { icon: "\u{e72c}"; label: "Refresh displays"; clicked => { root.command(1052, 0, ""); } }
                        }
                        for item in root.displays: CheckBox {
                            text: item.label; checked: item.checked; enabled: item.enabled;
                            toggled => { root.command(item.id, self.checked ? 1 : 0, ""); }
                        }
                        Label { height: 20px; text: "When the timer runs out"; font-weight: 600; }
                        HorizontalLayout {
                            height: root.width < 680px ? 58px : 38px; spacing: 8px;
                            Button {
                                min-width: 0px; preferred-width: 0px; horizontal-stretch: 1;
                                accessible-label: "Pure Black Overlay (#000000)";
                                text: root.width < 680px ? "Pure Black Overlay\n(#000000)" : "Pure Black Overlay (#000000)";
                                primary: !root.hardware; clicked => { if root.hardware { root.command(1005, 0, ""); } }
                            }
                            Button {
                                min-width: 0px; preferred-width: 0px; horizontal-stretch: 1;
                                accessible-label: "Hardware Screen Off (all monitors)";
                                text: root.width < 680px ? "Hardware Screen Off\n(all monitors)" : "Hardware Screen Off (all monitors)";
                                primary: root.hardware; clicked => { if !root.hardware { root.command(1005, 0, ""); } }
                            }
                        }
                        Label { height: 32px; font-size: 12px; color: AppColors.secondary; wrap: word-wrap; text: "Display selection applies to blackout only. Hardware standby always turns off all monitors."; }
                    }
                }
                Card {
                    height: root.details ? 418px + root.teams-statuses.length * 30px : 62px;
                    VerticalLayout {
                        padding: 12px; spacing: 10px;
                        Button { height: 38px; text: root.details ? "Activity & updates  -" : "Activity & updates  +"; clicked => { root.details = !root.details; } }
                        if root.details: VerticalLayout {
                            spacing: 8px;
                            Rectangle {
                                height: 78px + root.teams-statuses.length * 30px;
                                background: AppColors.canvas;
                                border-radius: 10px; border-width: 1px; border-color: AppColors.border;
                                VerticalLayout {
                                    padding: 12px; spacing: 8px;
                                    Label { height: 20px; text: "Teams activity"; font-weight: 600; }
                                    CheckBox { height: 24px; text: "Pause for selected Teams activity"; checked <=> root.teams; toggled => { root.command(1035, self.checked ? 1 : 0, ""); } }
                                    VerticalLayout {
                                        padding-left: 28px; spacing: 6px;
                                        for item in root.teams-statuses: CheckBox {
                                            height: 24px; text: item.label; checked: item.checked; enabled: root.teams;
                                            toggled => { root.command(item.id, self.checked ? 1 : 0, ""); }
                                        }
                                    }
                                }
                            }
                            CheckBox { height: 24px; text: "Pause after 5 continuous seconds of media"; checked <=> root.media; toggled => { root.command(1036, self.checked ? 1 : 0, ""); } }
                            Label { text: root.activity; height: 42px; wrap: word-wrap; color: AppColors.secondary; }
                            CheckBox { height: 24px; text: "Enable local diagnostics"; checked <=> root.diagnostics; toggled => { root.command(1028, self.checked ? 1 : 0, ""); } }
                            HorizontalLayout {
                                height: 38px;
                                Button { text: "Export diagnostics"; clicked => { root.command(1029, 0, ""); } }
                                Button { text: root.updating ? "Checking..." : "Check updates"; enabled: !root.updating; clicked => { root.command(1031, 0, ""); } }
                            }
                            Label { text: root.update-status; height: 42px; wrap: word-wrap; color: AppColors.secondary; }
                            Button { height: 38px; text: "Open verified download"; enabled: root.downloadable; clicked => { root.command(1033, 0, ""); } }
                        }
                    }
                }
            }
        }
    }
}

fn ui() -> Option<AppWindow> {
    UI.with(|value| value.borrow().as_ref().map(ComponentHandle::clone_strong))
}

pub fn show() {
    if let Err(error) = show_window() {
        native_app::show_startup_error(&format!("Could not open the settings window: {error}"));
    }
}

fn show_window() -> Result<(), slint::PlatformError> {
    let presentation = PRESENTATION.with(|state| state.borrow().clone());
    let window = match ui() {
        Some(window) => window,
        None => {
            let window = create_window()?;
            window.set_preferences(presentation.preferences);
            window.set_details(presentation.details);
            if let Some(position) = presentation.position {
                window.window().set_position(position);
            }
            if let Some(size) = presentation.size {
                window.window().set_size(size);
            }
            UI.with(|ui| *ui.borrow_mut() = Some(window.clone_strong()));
            window
        }
    };
    sync(true);
    window.window().set_minimized(false);
    window.window().set_maximized(presentation.maximized);
    window.show()?;
    window.set_scroll_y(presentation.scroll_y);
    window.window().with_winit_window(|window| {
        window.focus_window();
    });
    Ok(())
}

fn remember_geometry(window: &slint::Window) {
    window.with_winit_window(|window| {
        if window.is_minimized() == Some(true) || window.is_visible() == Some(false) {
            return;
        }
        PRESENTATION.with(|state| {
            let mut state = state.borrow_mut();
            state.maximized = window.is_maximized();
            if !state.maximized {
                state.position = window
                    .outer_position()
                    .ok()
                    .map(|position| slint::PhysicalPosition::new(position.x, position.y));
                let size = window.inner_size();
                if size.width > 0 && size.height > 0 {
                    state.size = Some(slint::PhysicalSize::new(size.width, size.height));
                }
            }
        });
    });
}

pub fn hide() -> bool {
    if let Some(window) = ui() {
        let visible = window.window().is_visible();
        remember_geometry(window.window());
        PRESENTATION.with(|state| {
            let mut state = state.borrow_mut();
            state.preferences = window.get_preferences();
            state.details = window.get_details();
            state.scroll_y = window.get_scroll_y();
        });
        if window.hide().is_err() {
            return false;
        }
        // Native callbacks can still be using the component until this event returns.
        let _ = slint::invoke_from_event_loop(|| {
            let hidden = UI.with(|ui| {
                let mut ui = ui.borrow_mut();
                if ui.as_ref().is_some_and(|ui| ui.window().is_visible()) {
                    None
                } else {
                    ui.take()
                }
            });
            if let Some(hidden) = hidden {
                native_app::ui_window_released();
                drop(hidden);
                PREVIOUS.with(|previous| previous.borrow_mut().take());
                let _ = slint::invoke_from_event_loop(|| {
                    if ui().is_none() {
                        native_app::reclaim_ui_working_set();
                    }
                });
            }
        });
        visible
    } else {
        false
    }
}

pub fn quit() {
    let _ = slint::quit_event_loop();
}

pub fn schedule_sync(force: bool) {
    if ui().is_none() {
        return;
    }
    FORCE.with(|pending| pending.set(pending.get() || force));
    if QUEUED.with(|queued| queued.replace(true)) {
        return;
    }
    if slint::invoke_from_event_loop(|| {
        QUEUED.with(|queued| queued.set(false));
        sync(FORCE.with(|force| force.replace(false)));
    })
    .is_err()
    {
        QUEUED.with(|queued| queued.set(false));
    }
}

fn entries(values: &[(i32, String, bool, bool)]) -> ModelRc<UiEntry> {
    ModelRc::new(VecModel::from(
        values
            .iter()
            .map(|(id, label, checked, enabled)| UiEntry {
                id: *id,
                label: label.into(),
                checked: *checked,
                enabled: *enabled,
            })
            .collect::<Vec<_>>(),
    ))
}

fn sync(force: bool) {
    let (Some(ui), Some(snapshot)) = (ui(), native_app::ui_snapshot()) else {
        return;
    };
    PREVIOUS.with(|previous| {
        let mut previous = previous.borrow_mut();
        if !force && previous.as_ref() == Some(&snapshot) {
            return;
        }
        let settings = &snapshot.settings;
        if previous.as_ref().map(|old| &old.timeout_text) != Some(&snapshot.timeout_text) {
            ui.set_timeout_value(snapshot.timeout_text.as_str().into());
        }
        ui.set_countdown(snapshot.countdown.as_str().into());
        ui.set_status(snapshot.status.as_str().into());
        ui.set_activity(snapshot.activity.as_str().into());
        ui.set_update_status(snapshot.update_status.as_str().into());
        ui.set_paused(snapshot.paused);
        ui.set_startup(settings.start_with_windows);
        ui.set_notification_banners(settings.show_notification_banners);
        ui.set_minimize_fullscreen(settings.minimize_fullscreen_after_blackout);
        ui.set_tray(settings.minimize_to_tray_on_close);
        ui.set_hotkey(settings.hotkey_enabled);
        ui.set_diagnostics(settings.diagnostics_enabled);
        ui.set_teams(settings.teams_detection_enabled);
        ui.set_media(settings.media_playback_detection_enabled);
        ui.set_hardware(settings.screen_action == "HardwarePowerOff");
        ui.set_controllers_connected(snapshot.controllers_connected);
        ui.set_controller_active(snapshot.controller_active);
        ui.set_updating(snapshot.updating);
        ui.set_downloadable(snapshot.downloadable);
        ui.set_theme_index(match settings.theme.as_str() {
            "Light" => 1,
            "Dark" => 2,
            _ => 0,
        });
        ui.set_idle_index(i32::from(settings.idle_mode == "KeyboardAndMouse"));
        ui.set_sensitivity_index(if settings.wake_sensitivity_pixels <= 5 {
            0
        } else if settings.wake_sensitivity_pixels >= 20 {
            2
        } else {
            1
        });
        if force || previous.as_ref().map(|old| &old.displays) != Some(&snapshot.displays) {
            ui.set_displays(entries(&snapshot.displays));
        }
        if force
            || previous.as_ref().map(|old| &old.teams_statuses) != Some(&snapshot.teams_statuses)
        {
            ui.set_teams_statuses(entries(&snapshot.teams_statuses));
        }
        let colors = ui.global::<AppColors>();
        colors.set_dark(snapshot.dark);
        colors.set_high_contrast(snapshot.high_contrast.is_some());
        if let Some((background, foreground)) = snapshot.high_contrast {
            colors.set_hc_background(slint::Color::from_argb_encoded(background));
            colors.set_hc_foreground(slint::Color::from_argb_encoded(foreground));
        }
        if previous.as_ref().map(|old| (old.dark, old.high_contrast))
            != Some((snapshot.dark, snapshot.high_contrast))
        {
            ui.invoke_apply_scheme(snapshot.dark);
            ui.window().with_winit_window(|window| {
                window.set_theme(if snapshot.high_contrast.is_some() {
                    None
                } else {
                    Some(if snapshot.dark {
                        winit::window::Theme::Dark
                    } else {
                        winit::window::Theme::Light
                    })
                });
            });
        }
        *previous = Some(snapshot);
    });
}

pub fn run(minimized: bool) -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|attributes| {
            let snapshot = native_app::ui_snapshot();
            attributes.with_theme(snapshot.and_then(|snapshot| {
                if snapshot.high_contrast.is_some() {
                    None
                } else {
                    Some(if snapshot.dark {
                        winit::window::Theme::Dark
                    } else {
                        winit::window::Theme::Light
                    })
                }
            }))
        })
        .select()?;
    slint::winit_030::invoke_from_active_event_loop(|event_loop| {
        event_loop.listen_device_events(winit::event_loop::DeviceEvents::Never);
        native_app::restore_input_registration();
    })
    .map_err(|error| slint::PlatformError::Other(error.to_string()))?;
    if !minimized {
        show_window()?;
    }
    let result = slint::run_event_loop_until_quit();
    UI.with(|ui| ui.borrow_mut().take());
    PREVIOUS.with(|previous| previous.borrow_mut().take());
    result
}

fn create_window() -> Result<AppWindow, slint::PlatformError> {
    let window = AppWindow::new()?;
    let configured = Cell::new(None);
    window.window().on_winit_window_event(move |window, event| {
        remember_geometry(window);
        window.with_winit_window(|window| {
            if let Ok(handle) = window.window_handle() {
                if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                    let key = (
                        handle.hwnd.get(),
                        (window.scale_factor() * 96.0).round() as u32,
                    );
                    if configured.replace(Some(key)) != Some(key) {
                        native_app::configure_ui_window(windows::Win32::Foundation::HWND(
                            handle.hwnd.get() as *mut _,
                        ));
                        native_app::restore_input_registration();
                    }
                }
            }
            if matches!(
                event,
                winit::event::WindowEvent::Occluded(true) | winit::event::WindowEvent::Resized(_)
            ) && window.is_minimized() == Some(true)
                && native_app::ui_minimize_to_tray()
            {
                let _ = slint::invoke_from_event_loop(|| {
                    if ui().is_some_and(|ui| {
                        let mut minimized = false;
                        ui.window().with_winit_window(|window| {
                            minimized = window.is_minimized() == Some(true);
                        });
                        minimized
                    }) {
                        hide();
                    }
                });
            }
        });
        EventResult::Propagate
    });
    window.on_command(|id, value, text: SharedString| {
        native_app::ui_command(id, value, text.as_str());
    });
    window.window().on_close_requested(|| {
        native_app::ui_close();
        slint::CloseRequestResponse::KeepWindowShown
    });
    Ok(window)
}
