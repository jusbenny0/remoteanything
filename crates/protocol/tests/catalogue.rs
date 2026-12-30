//! Exercise the files installed by install.sh with the same parser as the daemon.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use remoteanything_protocol::keys;
use remoteanything_protocol::message::Permission;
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
    for row in &remote.rows {
        assert!(!row.controls.is_empty(), "{id}: empty row");
        for control in &row.controls {
            let steps = match control {
                Control::Label { .. } => continue,
                Control::Touchpad { .. } => {
                    permissions.insert(Permission::Input);
                    vec!["touchpad".into()]
                }
                Control::Volume { .. } => {
                    permissions.insert(Permission::Audio);
                    vec!["volume".into()]
                }
                Control::Button { label, actions, .. } => {
                    assert!(!label.trim().is_empty(), "{id}: missing button label");
                    permissions.extend(actions.iter().filter_map(Action::permission));
                    for action in actions {
                        if let Action::Launch { app } = action {
                            // Keep this list in sync with the upstream .desktop files linked in TOML.
                            assert!(
                                matches!(app.as_str(), "org.kde.dolphin" | "org.kde.konsole"),
                                "{id}: unverified desktop ID {app}"
                            );
                        }
                    }
                    actions.iter().map(fingerprint).collect()
                }
            };
            assert!(controls.insert(steps), "{id}: repeated control actions");
        }
    }
    assert!(!controls.is_empty(), "{id}: no usable controls");
    assert_eq!(permissions, remote.permissions, "{id}: excess permissions");
    controls
}

#[test]
fn catalogue_is_valid_and_distinct() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
