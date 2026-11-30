//! Interactive 9-step Apple Official Mac mini M1 DFU Recovery Guide + Activation Lock Help Panel.

use crate::services::restore::build_12_stage_workflow;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation, ScrolledWindow};
use libadwaita as adw;
use libadwaita::prelude::*;

const OFFICIAL_STEPS: &[(&str, &str)] = &[
    (
        "1. Prepare the Second Mac",
        "Apple's officially supported Apple Silicon DFU Revive/Restore workflow requires a second Mac running macOS Sonoma 14 or later (with Finder) and at least 60 GB of available storage space.",
    ),
    (
        "2. Connect Power &amp; Internet",
        "Plug the host Mac into reliable AC power and ensure internet access to Apple's network (17.0.0.0/8) without VPN/proxy interference.",
    ),
    (
        "3. Connect USB-C Data Cable to Mac mini M1",
        "Use a USB-C to USB-C cable that supports data and charging (do NOT use a Thunderbolt 3 cable or USB hub). On Mac mini M1, plug it into the DFU port (leftmost Thunderbolt/USB-C port closest to Ethernet) and unplug everything from all other USB ports.",
    ),
    (
        "4. Enter DFU Mode (Desktop Mac — Official HT213662)",
        "Unplug the Mac mini from power. Press and hold the power button, plug the power cord back in while holding, and keep holding for up to 10 seconds until the host Mac shows the DFU window in Finder (blank screen on target Mac).",
    ),
    (
        "5. Wait for Finder on the Host Mac",
        "Open Finder on the second Mac. Select 'Mac' under Locations in the Finder sidebar once the DFU device appears.",
    ),
    (
        "6. Choose 'Revive Mac' First",
        "Always select 'Revive Mac' first. Revive updates firmware and recoveryOS while designed to preserve your data.",
    ),
    (
        "7. Understand 'Restore Mac' (Data Erasure)",
        "Only select 'Restore Mac' if Revive fails and all important data is backed up. Restore permanently erases all internal SSD data and reinstalls macOS.",
    ),
    (
        "8. Activation Lock Notice",
        "Even after a DFU Restore, Find My Activation Lock may still require the previously associated Apple Account and password.",
    ),
    (
        "9. Legitimate Ownership &amp; Apple Support",
        "Ask the previous owner to remove the Mac from Find My (icloud.com/find), or contact Apple Support with valid original proof of purchase.",
    ),
];

pub fn build_restore_guide_view() -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let title = Label::new(Some("Official Mac mini M1 Recovery Guide"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    container.append(&title);

    let ref_lbl = Label::new(Some(
        "Official Apple Documentation: https://support.apple.com/en-us/108900\nThis Linux application does NOT automate Finder or claim official Apple-supported Linux DFU restore.",
    ));
    ref_lbl.set_wrap(true);
    ref_lbl.set_xalign(0.0);
    ref_lbl.set_selectable(true);
    ref_lbl.add_css_class("dim-label");
    container.append(&ref_lbl);

    let steps_group = adw::PreferencesGroup::builder()
        .title("Step-by-Step Apple Finder DFU Workflow")
        .description("Prefer Revive Mac before Restore Mac to protect user data")
        .build();

    for (step_title, step_body) in OFFICIAL_STEPS {
        let row = adw::ActionRow::builder()
            .title(*step_title)
            .subtitle(*step_body)
            .build();
        steps_group.add(&row);
    }
    container.append(&steps_group);

    let workflow_group = adw::PreferencesGroup::builder()
        .title("12-Stage Guided Recovery Workflow (Diagnostics Default)")
        .description("Linux Apple Silicon DFU Restore is EXPERIMENTAL/BLOCKED unless all gates pass and user confirms")
        .build();
    for stage in build_12_stage_workflow() {
        let row = adw::ActionRow::builder()
            .title(format!(
                "Stage {}: {} [{}]",
                stage.number,
                stage.title,
                stage.state.label()
            ))
            .subtitle(&stage.description)
            .build();
        workflow_group.add(&row);
    }
    container.append(&workflow_group);

    // Dedicated Activation Lock Safety Help Panel (Section 9)
    let lock_group = adw::PreferencesGroup::builder()
        .title("Activation Lock Safety &amp; Legitimate Recovery")
        .description(
            "Activation Lock is an ownership-protection mechanism. Bypass is NOT supported.",
        )
        .build();

    for (h, b) in [
        (
            "Sign In with Previously Associated Apple Account",
            "Authenticate directly on the Mac with the Apple Account originally linked to Find My.",
        ),
        (
            "Previous Owner Removal via Find My",
            "Ask the previous owner to sign into https://www.icloud.com/find and remove the Mac from their account.",
        ),
        (
            "Official Apple Activation Lock Support",
            "Submit original proof of purchase (receipt/invoice with serial number) at https://al-support.apple.com/.",
        ),
    ] {
        let row = adw::ActionRow::builder().title(h).subtitle(b).build();
        lock_group.add(&row);
    }
    container.append(&lock_group);

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
