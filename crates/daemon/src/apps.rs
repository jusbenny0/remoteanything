//! Installed applications, from their `.desktop` files.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use remoteanything_protocol::message::ErrorCode;

use crate::error::Failure;
use crate::process;

/// Larger files are not descriptions of applications.
const MAX_BYTES: u64 = 256 * 1024;
const ICON_SIZE: u16 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub name: String,
    pub description: String,
    /// Name in the icon theme, or a path.
    pub icon: String,
    /// Class of its windows, if the file tells.
    pub window_class: String,
    /// Shown in menus. Others may still own windows.
    pub listed: bool,
}

/// By desktop file ID without the ending.
pub type Applications = BTreeMap<String, Application>;

/// Directories with data, the most important first.
fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let home = home.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    let system = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty());
    let system = system.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter().chain(std::env::split_paths(&system)).collect()
}

pub fn installed() -> Applications {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "KDE".into());
    let language = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|l| !l.is_empty()))
        .unwrap_or_default();
    read(&data_dirs(), &desktop, &language)
}

fn read(dirs: &[PathBuf], desktop: &str, language: &str) -> Applications {
    let mut found = Applications::new();
    let mut hidden = Vec::new();
    for dir in dirs {
        let mut files = Vec::new();
        collect(&dir.join("applications"), "", 0, &mut files);
        for (id, path) in files {
            // The first directory wins, also when it hides an application.
            if found.contains_key(&id) || hidden.contains(&id) {
                continue;
            }
            match std::fs::read_to_string(&path).ok().and_then(|text| parse(&text, desktop, language)) {
                Some(app) => drop(found.insert(id, app)),
                None => hidden.push(id),
            }
        }
    }
    found
}

/// Files below `dir` with their IDs: subdirectories are joined with a dash.
fn collect(dir: &Path, prefix: &str, depth: u8, files: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let (Some(name), Ok(meta)) = (name.to_str(), std::fs::metadata(entry.path())) else { continue };
        if meta.is_dir() && depth < 3 {
            collect(&entry.path(), &format!("{prefix}{name}-"), depth + 1, files);
        } else if let Some(name) =
            name.strip_suffix(".desktop").filter(|_| meta.is_file() && meta.len() <= MAX_BYTES)
        {
            files.push((format!("{prefix}{name}"), entry.path()));
        }
    }
}

/// `None` for everything that is not an application here.
fn parse(text: &str, desktop: &str, language: &str) -> Option<Application> {
    let entry: HashMap<&str, &str> = text
        .lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect();
    let get = |key: &str| entry.get(key).copied().unwrap_or_default();
    // `cs_CZ.UTF-8` finds `Name[cs_CZ]`, then `Name[cs]`, then `Name`.
    let country = language.split(['.', '@']).next().unwrap_or_default();
    let short = country.split('_').next().unwrap_or_default();
    let local = |key: &str| {
        let translated = [country, short].iter().find_map(|l| entry.get(format!("{key}[{l}]").as_str()));
        plain(translated.copied().unwrap_or(get(key)))
    };
    let mentions = |key: &str| get(key).split(';').any(|d| desktop.split(':').any(|own| own == d));
    let elsewhere = entry.contains_key("OnlyShowIn") && !mentions("OnlyShowIn") || mentions("NotShowIn");
    let name = local("Name");
    if get("Type") != "Application" || get("Hidden") == "true" || name.is_empty() {
        return None;
    }
    let missing = !get("TryExec").is_empty() && !is_program(get("TryExec"));
    Some(Application {
        name,
        description: local("Comment"),
        icon: get("Icon").to_string(),
        window_class: get("StartupWMClass").to_string(),
        listed: get("NoDisplay") != "true" && !elsewhere && !missing,
    })
}

/// Escapes of the format, and nothing that could confuse a reader.
fn plain(text: &str) -> String {
    let text = text.replace("\\s", " ").replace("\\n", " ").replace("\\t", " ").replace("\\\\", "\\");
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

fn is_program(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|d| d.join(name).is_file())
}

/// The picture behind an icon name.
pub fn icon(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| is_picture(p));
    }
    // A name, never a way to another directory.
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let theme = theme().unwrap_or_else(|| "breeze".into());
    let found = |theme: &str| {
        freedesktop_icons::lookup(name).with_size(ICON_SIZE).with_theme(theme).with_cache().find()
    };
    [theme.as_str(), "breeze", "hicolor"].into_iter().filter_map(found).find(|p| is_picture(p))
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "png" || e == "svg") && path.is_file()
}

/// Icon theme of Plasma.
fn theme() -> Option<String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    let text = std::fs::read_to_string(config.join("kdeglobals")).ok()?;
    let mut icons =
        text.lines().skip_while(|l| l.trim() != "[Icons]").skip(1).take_while(|l| !l.starts_with('['));
    icons.find_map(|l| l.strip_prefix("Theme=")).map(|t| t.trim().to_string())
}

/// Both helpers hand the application over to the desktop and return at once.
pub async fn launch(app: &str) -> Result<(), Failure> {
    let app = app.strip_suffix(".desktop").unwrap_or(app);
    let wait = Duration::from_secs(10);
    match process::hand_over(&["kstart", &format!("--application={app}")], wait).await {
        Err(e) if e.code == ErrorCode::Unavailable => {
            process::hand_over(&["gtk-launch", "--", app], wait).await
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITOR: &str = "# comment\n[Desktop Entry]\nType=Application\nName=Editor\nName[cs]=Psaní\n\
        Comment=Write\\nthings\nIcon=edit\nExec=editor %f\n[Desktop Action New]\nName=New\n";

    #[test]
    fn reads_what_a_menu_would_show() {
        let app = parse(EDITOR, "KDE", "cs_CZ.UTF-8").unwrap();
        assert_eq!((app.name.as_str(), app.description.as_str()), ("Psaní", "Write things"));
        assert!(app.listed && app.icon == "edit");
        assert_eq!(parse(EDITOR, "KDE", "de_DE").unwrap().name, "Editor");
        let with = |line: &str| parse(&EDITOR.replace("Icon=edit", line), "KDE", "");
        assert!(with("Hidden=true").is_none());
        assert!(parse(&EDITOR.replace("=Application", "=Link"), "KDE", "").is_none());
        for unlisted in
            ["NoDisplay=true", "OnlyShowIn=GNOME;", "NotShowIn=XFCE;KDE;", "TryExec=surely-not-installed"]
        {
            assert!(!with(unlisted).unwrap().listed, "{unlisted}");
        }
        assert!(with("OnlyShowIn=GNOME;KDE;").unwrap().listed && with("TryExec=sh").unwrap().listed);
    }

    #[test]
    fn the_first_directory_wins() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("own/applications/a.desktop", &EDITOR.replace("Name=Editor", "Name=Mine"));
        write("own/applications/b.desktop", &EDITOR.replace("Icon=edit", "Hidden=true"));
        for id in ["a", "b", "kde/c"] {
            write(&format!("system/applications/{id}.desktop"), EDITOR);
        }
        let apps = read(&[dir.path().join("own"), dir.path().join("system")], "KDE", "");
        let names: Vec<_> = apps.iter().map(|(id, a)| (id.as_str(), a.name.as_str())).collect();
        assert_eq!(names, [("a", "Mine"), ("kde-c", "Editor")]);
    }

    #[test]
    fn icons_are_pictures_only() {
        let dir = tempfile::tempdir().unwrap();
        let (picture, secret) = (dir.path().join("a.png"), dir.path().join("key.pem"));
        std::fs::write(&picture, "").unwrap();
        std::fs::write(&secret, "").unwrap();
        assert_eq!(icon(picture.to_str().unwrap()), Some(picture.clone()));
        assert_eq!(icon(secret.to_str().unwrap()), None);
        assert!(icon("../../a.png").is_none() && icon("").is_none());
    }
}
