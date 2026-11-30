//! Polished GTK4 CSS stylesheet for Apple Silicon DFU Studio v2.0.0.
//! High-contrast dark & light theme compatibility on the indigo-to-teal Hero Showcase card.

use gtk4::gdk::Display;
use gtk4::{CssProvider, STYLE_PROVIDER_PRIORITY_APPLICATION};

const APP_CSS: &str = r#"
.hero-showcase {
    background-image: linear-gradient(160deg, #475885 0%, #24728a 52%, #0a8279 100%);
    border-radius: 16px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.24);
    color: #ffffff;
}

.hero-showcase label {
    color: #ffffff;
}

.hero-title {
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.2px;
    color: #ffffff;
}

.hero-spec-row {
    font-size: 13.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.96);
}

.hero-spec-muted {
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.84);
}

entry.hero-ipsw-entry {
    background-image: none;
    background-color: rgba(15, 23, 42, 0.50);
    color: #ffffff;
    caret-color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.34);
    border-radius: 10px;
    padding: 6px 12px;
}

entry.hero-ipsw-entry text {
    color: #ffffff;
}

entry.hero-ipsw-entry:focus-within {
    border-color: rgba(255, 255, 255, 0.78);
}

button.hero-glass-btn {
    background-image: none;
    background-color: rgba(15, 23, 42, 0.45);
    color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.42);
    border-radius: 10px;
    font-weight: 700;
    padding: 8px 18px;
}

button.hero-glass-btn label {
    color: #ffffff;
}

button.hero-glass-btn:hover {
    background-color: rgba(15, 23, 42, 0.65);
}

button.hero-start-btn {
    background-image: none;
    background-color: rgba(15, 23, 42, 0.48);
    color: #ffffff;
    border: 1.5px solid rgba(255, 255, 255, 0.52);
    border-radius: 10px;
    font-size: 15px;
    font-weight: 700;
    min-width: 220px;
    min-height: 44px;
}

button.hero-start-btn label {
    color: #ffffff;
}

button.hero-start-btn:hover {
    background-color: rgba(15, 23, 42, 0.68);
}

.hero-progress trough {
    min-height: 6px;
    border-radius: 0px;
    background-color: rgba(0, 0, 0, 0.25);
}

.hero-progress progress {
    min-height: 6px;
    border-radius: 0px;
    background-color: #30d158;
}

.hero-status-strip {
    background-color: rgba(0, 0, 0, 0.24);
    border-bottom-left-radius: 16px;
    border-bottom-right-radius: 16px;
    padding: 12px 18px;
}

.hero-status-text {
    font-size: 13.5px;
    font-weight: 600;
    color: #ffffff;
}

.live-report-card {
    border-radius: 12px;
    padding: 14px 16px;
}

.configurator-tile {
    border-radius: 14px;
    padding: 14px 12px;
    border: 1px solid alpha(currentColor, 0.14);
    background-color: alpha(currentColor, 0.04);
}

.configurator-badge {
    background-color: #0a84ff;
    color: #ffffff;
    border-radius: 999px;
    padding: 3px 10px;
    font-size: 10.5px;
    font-weight: 700;
}

.dfu-banner-ok {
    background-color: #1f7a3d;
    color: #ffffff;
    border-radius: 12px;
    padding: 12px 16px;
}

.dfu-banner-warn {
    background-color: #9a5b00;
    color: #ffffff;
    border-radius: 12px;
    padding: 12px 16px;
}

.dfu-banner-off {
    background-color: #8c2620;
    color: #ffffff;
    border-radius: 12px;
    padding: 12px 16px;
}

.dfu-banner-ok label,
.dfu-banner-warn label,
.dfu-banner-off label {
    color: #ffffff;
}

.hdmi-viewport {
    background-color: #0b0f17;
    color: rgba(255, 255, 255, 0.88);
    border-radius: 14px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    padding: 12px;
}

.hdmi-viewport label {
    color: rgba(255, 255, 255, 0.85);
}
"#;

pub fn install_app_css() {
    let provider = CssProvider::new();
    provider.load_from_string(APP_CSS);
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
