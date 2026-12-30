//! Exercise the remotes built into the daemon with the same parser as the daemon.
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

// Names of programs and words that are the same in Czech.
const SAME_IN_CZECH: [&str; 28] = [
    "Audacious",
    "Big Picture",
    "Dolphin",
    "Enter",
    "Evince",
    "Gwenview",
    "Jellyfin",
    "JRiver Media Center",
    "Kdenlive",
    "Kodi",
    "Konsole",
    "Krita",
    "LibreOffice Impress",
    "LibreOffice Writer",
    "OBS Studio",
    "Plex Desktop",
    "Plex Media Player",
    "Prime Video",
    "Rhythmbox",
    "Spotify",
    "Steam",
    "Symbol",
    "Telegram Desktop",
    "Touchpad",
    "VS Code",
    "Video",
    "YouTube",
    "Zathura",
];

fn check_czech(remote: &Remote) {
    let id = &remote.id;
    let czech = remote.translations.get("cs").unwrap_or_else(|| panic!("{id}: no Czech"));
    let texts = remote.texts();
    for (text, translation) in czech {
        assert!(texts.contains(text.as_str()), "{id}: {text:?} is not in the remote");
        assert_ne!(text, translation, "{id}: leave out a text that stays the same");
    }
    for text in texts {
        // Digits, F1, OK, VLC; cmus and mpv are written in lower case.
        let sign = !text.contains(char::is_lowercase) || ["cmus", "mpv"].contains(&text);
        assert!(
            sign || SAME_IN_CZECH.contains(&text) || czech.contains_key(text),
            "{id}: {text:?} has no Czech translation"
        );
    }
}

/// Screens of the client that stand in one list with the remotes, or next to it.
const SCREENS: [&str; 24] = [
    "Applications",
    "Windows",
    "Screen",
    "Running programs",
    "Files",
    "Clipboard",
    "Sound",
    "Power",
    "Mouse",
    "Keyboard",
    "Media",
    "Remotes",
    "Aplikace",
    "Okna",
    "Obrazovka",
    "Spuštěné programy",
    "Soubory",
    "Schránka",
    "Zvuk",
    "Napájení",
    "Myš",
    "Klávesnice",
    "Média",
    "Ovladače",
];

/// Keys for any window, or for a page that cannot be told from others in a browser.
const KEYS_ANYWHERE: [&str; 20] = [
    "digits",
    "function-keys",
    "google-slides",
    "jriver",
    "magnifier",
    "minecraft",
    "netflix-disney",
    "plasma-desktops",
    "plasma-windows",
    "prime-video",
    "projector",
    "slides",
    "stremio",
    "teams",
    "vimeo",
    "windows",
    "windows-desktops",
    "windows-snap",
    "workspaces",
    "youtube",
];

// Keys for one program must not end up in another.
fn check_focus(remote: &Remote) {
    let id = remote.id.as_str();
    let mut actions = remote.controls().flat_map(Control::actions);
    let presses = actions.any(|a| matches!(a, Action::Keys { .. } | Action::Text { .. }));
    let anywhere = KEYS_ANYWHERE.contains(&id);
    assert_eq!(remote.focus, presses && !anywhere, "{id}: focus = true belongs to keys for one program");
    for control in remote.controls().filter(|_| remote.focus) {
        // The phone presses these itself, whatever is in front.
        let Control::Button { hold: Some(key), .. } = control else { continue };
        assert_eq!(key, "f13", "{id}: a held key does not wait for the window");
    }
}

/// Where a button lies in the first rows, from 0 to 1.
fn sides(remote: &Remote, wanted: &str) -> Option<(f32, f32)> {
    remote.rows.iter().filter(|row| !row.more).find_map(|row| {
        let (mut left, mut found) = (0.0, None);
        for control in &row.controls {
            let Control::Button { id, width, .. } = control else { return None };
            let right = left + f32::from(*width);
            if id == wanted {
                found = Some((left, right));
            }
            left = right;
        }
        found.map(|(from, to)| (from / left, to / left))
    })
}

// People press Next without looking, so nothing that ends the show is above it.
fn check_end(remote: &Remote) {
    for end in ["end", "exit"] {
        let next = sides(remote, "next").or_else(|| sides(remote, "forward"));
        if let (Some(end), Some(next)) = (sides(remote, end), next) {
            assert!(end.0 == 0.0 && end.1 < next.0, "{}: End is too close to Next", remote.id);
        }
    }
}

#[test]
fn catalogue_is_valid_and_distinct() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let index = fs::read_to_string(root.join("docs/CATALOGUE.md")).unwrap();
    let (index, _) = index.split_once("## How the controls work").unwrap();
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut layouts = BTreeMap::new();
    let mut czech_names = BTreeSet::new();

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
        check_focus(&remote);
        let name = remote.name.as_str();
        let czech = remote.translations.get("cs").and_then(|cs| cs.get(name)).map_or(name, String::as_str);
        for (name, names) in [(name, &mut names), (czech, &mut czech_names)] {
            // The same program on another system; nobody sees both.
            let system = if id.ends_with("-windows") { " on windows" } else { "" };
            assert!(names.insert(name.to_lowercase() + system), "{id}: duplicate name {name:?}");
            assert!(!SCREENS.contains(&name), "{id}: a screen of the phone is also called {name:?}");
        }
        assert!(
            text.lines().any(|line| line.starts_with("# https://"))
                && text.starts_with("# Checked ")
                && text.contains("Live testing:"),
            "{id}: missing verification record"
        );
        check_czech(&remote);
        check_end(&remote);
        if let Some(other) = layouts.insert(check_controls(&remote), id.clone()) {
            panic!("{id} duplicates the controls of {other}");
        }
    }
    assert!(!ids.is_empty(), "empty catalogue");
}

#[test]
fn the_example_keeps_end_away_from_next() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/remotes/presentation.toml");
    let remote = Remote::from_toml(&fs::read_to_string(example).unwrap()).unwrap();
    // Without these the check would pass by finding nothing.
    assert!(sides(&remote, "end").is_some() && sides(&remote, "forward").is_some());
    check_end(&remote);
}
