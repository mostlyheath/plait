//! Settings → New threads, Agent harnesses: a row that needs nothing shows its
//! icon, name, and one state word; one that needs attention adds a short
//! state, and the rest is the row's hover text and accessible description.
use super::*;

const MISSING: &str = "Claude Code was not found. Install Claude Code 2.1.290 or newer.";

/// Pi ready, Codex newer than tested, Claude Code not installed.
fn rows(h: &mut Harness) {
    h.update(|p, window, cx| {
        p.show_settings(true, window, cx);
        p.settings_tab = SettingsTab::NewThreads;
        let mut list = claude_harnesses("not_installed", Some(MISSING));
        list.harnesses[1].note = Some(NEWER.into());
        list.harnesses[2].installable = Some("2.1.326".into());
        p.host.connection.status.as_mut().unwrap().protocol_version = 4;
        p.inject_harnesses(Some(list));
        p.sync_composer(cx);
        p.settings_scroll.scroll_to_bottom();
    });
    h.settle();
}

pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let mut h = Harness::new(repo, out, width, height);
    h.connect(repo, false);
    rows(&mut h);
    capture_both(&mut h, &format!("harness-rows-{suffix}"));
}

#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn settings_harnesses_snapshots() {
    if !isolated("settings_harnesses::settings_harnesses_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-harness-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    walk(&repo, Some(&output), "wide", 1380., 860.);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// A row says no sentence; its description holds what the host reported.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_harness_row_keeps_its_detail_in_its_description() {
    if !isolated("settings_harnesses::a_harness_row_keeps_its_detail_in_its_description") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-harness-rows-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 1380., 1400.);
    h.connect(&repo, false);
    rows(&mut h);
    let frame = h.draw_a11y();
    let drawn = |text: &str| {
        frame
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some(text) || n.value.as_deref() == Some(text))
    };
    for sentence in [NEWER, MISSING] {
        assert!(!drawn(sentence), "{sentence} is not a line of the row");
    }
    assert!(drawn("Not installed") && drawn("Ready"));
    let described = |label: &str, text: &str| {
        frame.nodes.iter().any(|n| {
            n.label.as_deref() == Some(label)
                && n.description.as_deref().is_some_and(|d| d.contains(text))
        })
    };
    assert!(described("Codex: Ready", NEWER));
    assert!(described("Codex: Ready", "Version 0.170.0"));
    assert!(described("Claude Code: Not installed", MISSING));
    std::fs::remove_dir_all(scratch).unwrap();
}
