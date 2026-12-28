//! Settings, Help, the examples and the Trace Challenge, driven as a user drives them.

mod common;

use common::*;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use plottracer_app::challenge::Phase;
use plottracer_app::workspace::Workspace;

#[test]
fn help_opens_from_its_button_and_from_f1_and_an_example_from_it() {
    let mut h = open();
    press(&mut h, "Help (F1)");
    shot(&mut h, "help-menu");
    press(&mut h, "How to use PlotTracer");
    assert!(h.query_by_label_contains("The workflow").is_some() || h.query_by_label_contains("THE WORKFLOW").is_some());
    shot(&mut h, "help-overlay");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label_contains("THE WORKFLOW").is_none());
    h.key_press(egui::Key::F1);
    h.run_steps(3);
    press(&mut h, "Close help");
    assert!(h.query_by_label_contains("THE WORKFLOW").is_none());

    open_example(&mut h, "Donut flavours");
    let w = &h.state().w;
    assert_eq!((w.config_id.as_str(), w.image_name.as_str(), w.is_dirty()), ("pie", "Donut flavours", false));
    h.get_by_role_and_label(Role::Button, "Capture figure");
    shot(&mut h, "help-example");
}

#[test]
fn settings_are_changed_kept_and_put_back() {
    let dir = std::env::temp_dir().join(format!("plottracer-settings-walk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut h = open();
    h.state_mut().use_config_dir(dir.clone());
    press(&mut h, "Settings");
    shot(&mut h, "settings");
    h.get_by_role_and_label(Role::CheckBox, "Decimal comma").click();
    h.run_steps(3);
    assert!(h.state().settings.now.decimal_comma, "the panel stays open while it is used");
    h.get_by_role_and_label(Role::TextInput, "Grid removal tolerance").focus();
    h.run_steps(2);
    type_over(&mut h, "999");
    assert!(h.query_by_label("1 to 255").is_some());
    assert_eq!(h.state().settings.now.grid_removal_tolerance, 40.0);
    shot(&mut h, "settings-out-of-range");
    type_over(&mut h, "90");
    assert_eq!(h.state().w.grid_removal.tolerance, 90.0);
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!((&kept["decimalComma"], &kept["gridRemovalTolerance"]), (&serde_json::json!(true), &serde_json::json!(90)));
    press(&mut h, "Restore defaults");
    assert_eq!(h.state().settings.now, Default::default());
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!((&kept["decimalComma"], &kept["gridRemovalTolerance"]), (&serde_json::json!(false), &serde_json::json!(40)));
    assert_eq!(h.state().w.grid_removal.tolerance, 40.0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_challenge_is_played_from_start_to_finish() {
    let dir = std::env::temp_dir().join(format!("plottracer-challenge-walk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // a game that has the bar chart in it, for the category step no round shows
    let with_bars = |seed: &u32| {
        std::fs::write(dir.join("challenge-seed.json"), seed.to_string()).unwrap();
        let mut w = Workspace::default();
        w.challenge.dir = Some(dir.clone());
        w.start_challenge();
        w.challenge.rounds().contains(&"bar")
    };
    assert!((0..200).any(|seed| with_bars(&seed)));
    let mut h = open();
    h.state_mut().use_config_dir(dir.clone());
    press(&mut h, "Help (F1)");
    press(&mut h, "Take The Trace Challenge");
    shot(&mut h, "challenge-intro");
    press(&mut h, "Start the challenge");
    let mut named = 0;
    for round in 0..4 {
        assert_eq!(h.state().w.challenge.phase, Some(Phase::Playing));
        assert!(h.query_by_label(&format!("Round {}/4", round + 1)).is_some());
        // only the values are read in a round: no category step on the calibration card
        if let Some(step) = &h.state().w.session.get_config().second_stage {
            assert!(h.query_by_role_and_label(Role::Button, step.ending).is_none(), "round {round}");
            named += 1;
        }
        let img = h.state().w.image.clone().unwrap();
        click_figure(&mut h, img.width as f64 * 0.4, img.height as f64 * 0.4);
        if round == 0 {
            shot(&mut h, "challenge-round");
        }
        press(&mut h, "Done");
        assert!(h.query_by_label("Round time").is_some());
        shot(&mut h, &format!("challenge-reveal-{round}"));
        press(&mut h, if round == 3 { "See results \u{2192}" } else { "Next round \u{2192}" });
    }
    assert!(named > 0, "one of these rounds has categories");
    h.event(egui::Event::Text("David".into()));
    h.run_steps(20);
    shot(&mut h, "challenge-results");
    press(&mut h, "Save");
    assert!(h.query_by_label("David").is_some());
    shot(&mut h, "challenge-saved");
    press(&mut h, "Finish");
    assert!(h.state().w.image.is_none() && h.state().w.challenge.phase.is_none());
    h.get_by_role_and_label(Role::Button, "Open Image\u{2026}");
    assert!(std::fs::read_to_string(dir.join("challenge-scores.json")).unwrap().contains("David"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_pdf_example_opens_at_its_first_page() {
    let mut h = open();
    open_example(&mut h, "Multi-page PDF - 3 figures");
    for _ in 0..400 {
        h.step();
        if h.state().w.image.is_some() || h.state().w.error.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
    assert_eq!(h.state().w.error, None);
    assert!(h.state().w.image.is_some());
    assert_eq!(h.state().w.documents.source.as_ref().and_then(|s| s.name.clone()).as_deref(), Some("Multi-page PDF - 3 figures"));
    shot(&mut h, "help-pdf-example");
}
