//! Settings view (Theme, Target Model, Intervals, Paths, Reduced Motion, Save & Reset).

use crate::config::{AppConfig, ThemePreference};
use crate::models::device::TargetModel;
use crate::ui::UiContext;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, DropDown, Entry, Label, Orientation, ScrolledWindow, SpinButton, Stack,
    StackTransitionType, StringList, Switch,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::PathBuf;

pub fn apply_theme(pref: ThemePreference) {
    let style = adw::StyleManager::default();
    match pref {
        ThemePreference::System => style.set_color_scheme(adw::ColorScheme::Default),
        ThemePreference::Light => style.set_color_scheme(adw::ColorScheme::ForceLight),
        ThemePreference::Dark => style.set_color_scheme(adw::ColorScheme::ForceDark),
    }
}

pub fn build_settings_view(ctx: UiContext, nav_stack: Stack) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let title = Label::new(Some("Settings"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    container.append(&title);

    let cfg = ctx.config.borrow().clone();

    let appearance_group = adw::PreferencesGroup::builder()
        .title("Appearance &amp; Accessibility")
        .build();

    let theme_dd = DropDown::new(
        Some(StringList::new(&["System", "Light", "Dark"])),
        gtk4::Expression::NONE,
    );
    theme_dd.set_valign(gtk4::Align::Center);
    theme_dd.set_selected(match cfg.theme {
        ThemePreference::System => 0,
        ThemePreference::Light => 1,
        ThemePreference::Dark => 2,
    });
    let theme_row = adw::ActionRow::builder().title("Color Theme").build();
    theme_row.add_suffix(&theme_dd);

    let reduced_switch = Switch::new();
    reduced_switch.set_valign(gtk4::Align::Center);
    reduced_switch.set_active(cfg.reduced_motion);
    let motion_row = adw::ActionRow::builder()
        .title("Reduced Motion")
        .subtitle("Minimize UI transition animations")
        .build();
    motion_row.add_suffix(&reduced_switch);

    appearance_group.add(&theme_row);
    appearance_group.add(&motion_row);
    container.append(&appearance_group);

    let diag_group = adw::PreferencesGroup::builder()
        .title("Diagnostics, Network &amp; Storage")
        .build();

    let target_names: Vec<&str> = TargetModel::ALL
        .iter()
        .map(TargetModel::display_name)
        .collect();
    let target_dd = DropDown::new(Some(StringList::new(&target_names)), gtk4::Expression::NONE);
    target_dd.set_valign(gtk4::Align::Center);
    target_dd.set_selected(
        TargetModel::ALL
            .iter()
            .position(|m| *m == cfg.target_model)
            .unwrap_or(0) as u32,
    );
    let target_row = adw::ActionRow::builder()
        .title("Default Target Model")
        .build();
    target_row.add_suffix(&target_dd);

    let interval_spin = SpinButton::with_range(2.0, 300.0, 1.0);
    interval_spin.set_valign(gtk4::Align::Center);
    interval_spin.set_value(cfg.refresh_interval_secs as f64);
    let interval_row = adw::ActionRow::builder()
        .title("USB Poll Interval (seconds)")
        .build();
    interval_row.add_suffix(&interval_spin);

    let timeout_spin = SpinButton::with_range(3.0, 120.0, 1.0);
    timeout_spin.set_valign(gtk4::Align::Center);
    timeout_spin.set_value(cfg.network_timeout_secs as f64);
    let timeout_row = adw::ActionRow::builder()
        .title("Network Timeout (seconds)")
        .build();
    timeout_row.add_suffix(&timeout_spin);

    let dl_entry = Entry::builder()
        .text(cfg.download_dir.to_string_lossy().as_ref())
        .valign(gtk4::Align::Center)
        .width_chars(28)
        .build();
    let dl_row = adw::ActionRow::builder()
        .title("Download Directory")
        .build();
    dl_row.add_suffix(&dl_entry);

    let rep_entry = Entry::builder()
        .text(cfg.report_dir.to_string_lossy().as_ref())
        .valign(gtk4::Align::Center)
        .width_chars(28)
        .build();
    let rep_row = adw::ActionRow::builder()
        .title("Report Destination")
        .build();
    rep_row.add_suffix(&rep_entry);

    diag_group.add(&target_row);
    diag_group.add(&interval_row);
    diag_group.add(&timeout_row);
    diag_group.add(&dl_row);
    diag_group.add(&rep_row);
    container.append(&diag_group);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    let save_btn = Button::with_label("Save Settings");
    save_btn.add_css_class("suggested-action");
    let reset_btn = Button::with_label("Reset to Defaults");
    actions.append(&save_btn);
    actions.append(&reset_btn);
    container.append(&actions);

    let status_lbl = Label::new(Some(&format!(
        "Config path: {}",
        AppConfig::default_config_path().display()
    )));
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("dim-label");
    container.append(&status_lbl);

    {
        let ctx = ctx.clone();
        let theme_dd = theme_dd.clone();
        let reduced_switch = reduced_switch.clone();
        let target_dd = target_dd.clone();
        let interval_spin = interval_spin.clone();
        let timeout_spin = timeout_spin.clone();
        let dl_entry = dl_entry.clone();
        let rep_entry = rep_entry.clone();
        let status_lbl = status_lbl.clone();
        let nav_stack = nav_stack.clone();

        save_btn.connect_clicked(move |_| {
            let theme = match theme_dd.selected() {
                1 => ThemePreference::Light,
                2 => ThemePreference::Dark,
                _ => ThemePreference::System,
            };
            let target = TargetModel::ALL
                .get(target_dd.selected() as usize)
                .copied()
                .unwrap_or(TargetModel::MacMiniM1);

            let mut updated = ctx.config.borrow().clone();
            updated.theme = theme;
            updated.target_model = target;
            updated.refresh_interval_secs = interval_spin.value() as u64;
            updated.network_timeout_secs = timeout_spin.value() as u64;
            updated.download_dir = PathBuf::from(dl_entry.text().trim());
            updated.report_dir = PathBuf::from(rep_entry.text().trim());
            updated.reduced_motion = reduced_switch.is_active();

            let path = AppConfig::default_config_path();
            match updated.save_to(&path) {
                Ok(()) => {
                    apply_theme(updated.theme);
                    nav_stack.set_transition_type(if updated.reduced_motion {
                        StackTransitionType::None
                    } else {
                        StackTransitionType::Crossfade
                    });
                    *ctx.config.borrow_mut() = updated;
                    status_lbl.set_text(&format!("[PASS] Saved settings to {}", path.display()));
                    ctx.logger.info("settings", "Configuration saved.");
                }
                Err(e) => {
                    status_lbl.set_text(&format!("[FAIL] {e}"));
                    ctx.logger.error("settings", &e.to_string());
                }
            }
        });
    }

    {
        let ctx = ctx.clone();
        let status_lbl = status_lbl.clone();
        reset_btn.connect_clicked(move |_| {
            let def = AppConfig::default();
            let path = AppConfig::default_config_path();
            let _ = def.save_to(&path);
            apply_theme(def.theme);
            nav_stack.set_transition_type(if def.reduced_motion {
                StackTransitionType::None
            } else {
                StackTransitionType::Crossfade
            });
            theme_dd.set_selected(0);
            reduced_switch.set_active(def.reduced_motion);
            target_dd.set_selected(0);
            interval_spin.set_value(def.refresh_interval_secs as f64);
            timeout_spin.set_value(def.network_timeout_secs as f64);
            dl_entry.set_text(&def.download_dir.to_string_lossy());
            rep_entry.set_text(&def.report_dir.to_string_lossy());
            *ctx.config.borrow_mut() = def;
            status_lbl.set_text("[PASS] Settings reset to safe defaults.");
            ctx.logger
                .info("settings", "Configuration reset to defaults.");
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
