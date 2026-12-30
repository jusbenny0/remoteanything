//! Exercise the files installed by install.sh with the same parser as the daemon.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use remoteanything_protocol::keys;
use remoteanything_protocol::remote::{Action, Control, Remote};

// Same action under another label, key alias or modifier order.
fn fingerprint(action: &Action) -> String {
    if let Action::Keys { keys } = action {
        let mut codes: Vec<_> =
            keys::parse_combo(keys).unwrap().iter().map(|key| keys::code(key).unwrap()).collect();
        let key = codes.pop().unwrap();
        codes.sort_unstable();
        format!("keys {codes:?} {key}")
    } else {
        serde_json::to_string(action).unwrap()
    }
}

fn check_controls(remote: &Remote) -> BTreeSet<Vec<String>> {
    let id = &remote.id;
    let mut permissions = BTreeSet::new();
    let mut controls = BTreeSet::new();
    let mut expanded = false;
    let mut primary = 0;
    for row in &remote.rows {
        assert!(!row.controls.is_empty(), "{id}: empty row");
        assert!(!expanded || row.more, "{id}: primary row after More");
        expanded = row.more;
        if !expanded {
            primary += row.controls.len();
        }
        for control in &row.controls {
            permissions.extend(control.permissions());
            let steps = match control {
                Control::Label { .. } => continue,
                Control::Touchpad { .. } => vec!["touchpad".into()],
                Control::Volume { .. } => vec!["volume".into()],
                Control::Keyboard { .. } => vec!["keyboard".into()],
                Control::NowPlaying { player, .. } => vec![format!("now_playing {player:?}")],
                Control::Button { label, actions, hold, .. } => {
                    assert!(!label.trim().is_empty(), "{id}: missing button label");
                    for action in actions {
                        if let Action::Launch { app } = action {
                            // Keep this list in sync with the upstream .desktop files linked in TOML.
                            assert!(
                                matches!(app.as_str(), "org.kde.dolphin" | "org.kde.konsole"),
                                "{id}: unverified desktop ID {app}"
                            );
                        }
                    }
                    if let Some(key) = hold {
                        vec![format!("hold {}", keys::code(key).unwrap())]
                    } else {
                        actions.iter().map(fingerprint).collect()
                    }
                }
                _ => panic!("{id}: add a catalogue check before shipping a new control type"),
            };
            assert!(controls.insert(steps), "{id}: repeated control actions");
        }
    }
    // A numeric keypad needs its full grid on one screen. Kodi needs a direction
    // pad with OK and Back, next to volume and play/pause.
    let limit = match id.as_str() {
        "digits" => usize::MAX,
        "kodi" => 8,
        _ => 6,
    };
    assert!(primary <= limit, "{id}: put secondary controls in More");
    assert!(!controls.is_empty(), "{id}: no usable controls");
    assert_eq!(permissions, remote.permissions, "{id}: excess permissions");
    controls
}

#[test]
fn catalogue_is_valid_and_distinct() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let index = fs::read_to_string(root.join("docs/CATALOGUE.md")).unwrap();
    let (index, _) = index.split_once("## How the controls work").unwrap();
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut layouts = BTreeMap::new();

    for entry in fs::read_dir(root.join("remotes")).unwrap() {
        let path = entry.unwrap().path();
        assert_eq!(path.extension().and_then(|s| s.to_str()), Some("toml"), "{path:?}");
        let text = fs::read_to_string(&path).unwrap();
        // Validates format, button IDs, key combos, launch syntax, hosts and required grants.
        let remote = Remote::from_toml(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let id = &remote.id;
        assert_eq!(path.file_stem().unwrap(), id.as_str(), "{path:?}");
        assert!(ids.insert(id.clone()), "duplicate ID {id}");
        assert!(index.contains(&format!("(../remotes/{id}.toml)")), "{id}: missing from the index");
        assert!(
            !root.join("examples/remotes").join(format!("{id}.toml")).exists(),
            "{id}: importing this remote would overwrite a shipped example"
        );
        assert!(names.insert(remote.name.trim().to_lowercase()), "{id}: duplicate name");
        assert!(
            text.lines().any(|line| line.starts_with("# https://"))
                && text.starts_with("# Checked ")
                && text.contains("Live testing:"),
            "{id}: missing verification record"
        );
        if let Some(other) = layouts.insert(check_controls(&remote), id.clone()) {
            panic!("{id} duplicates the controls of {other}");
        }
    }
    assert!(!ids.is_empty(), "empty catalogue");
}
