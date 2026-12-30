//! Installed applications: everything in the list that the Start menu shows.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW,
    HBITMAP, ReleaseDC,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
    KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY,
};
use windows::core::{HSTRING, Interface, PWSTR};

use super::{disk, on_shell_thread};
use crate::apps::{Application, Applications};
use crate::error::Failure;

pub const OFFERED: bool = true;

const ICON_SIZE: i32 = 64;
/// Reading the list takes a while, and it hardly ever changes.
const FRESH: Duration = Duration::from_secs(30);

/// Programs known by another name elsewhere, so that one remote fits both.
const NAMES: &[(&str, &str)] = &[
    ("blender-launcher", "blender"),
    ("brave", "brave-browser"),
    ("chrome", "google-chrome"),
    ("jellyfin desktop", "org.jellyfin.JellyfinDesktop"),
    ("jellyfinmediaplayer", "org.jellyfin.JellyfinDesktop"),
    ("kdenlive", "org.kde.kdenlive"),
    ("krita", "org.kde.krita"),
    ("msedge", "microsoft-edge"),
    ("obs32", "obs"),
    ("obs64", "obs"),
    ("opera", "com.opera.Opera"),
    ("plex", "tv.plex.PlexDesktop"),
    ("simpress", "libreoffice-impress"),
    ("spotifyab.spotifymusic-spotify", "spotify"),
    ("swriter", "libreoffice-writer"),
    ("telegram", "org.telegram.desktop"),
];

/// They start something else, so their own name says nothing.
const STARTERS: &[&str] = &[
    "chrome_proxy",
    "cmd",
    "conhost",
    "control",
    "explorer",
    "java",
    "javaw",
    "mmc",
    "msedge_proxy",
    "msiexec",
    "powershell",
    "pwa_launcher",
    "python",
    "pythonw",
    "rundll32",
    "update",
    "wscript",
];

struct Entry {
    app: Application,
    /// How the list calls it.
    item: String,
}

type Entries = Arc<BTreeMap<String, Entry>>;

static KNOWN: Mutex<Option<(Instant, Entries)>> = Mutex::new(None);

/// The name of a program file, without the ending.
pub fn stem(path: &str) -> Option<String> {
    let path = Path::new(path);
    let is_program = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    is_program.then(|| path.file_stem()?.to_str().map(str::to_lowercase)).flatten()
}

fn elsewhere(name: String) -> String {
    if name.strip_prefix("gimp-").is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) {
        return "gimp".into();
    }
    NAMES.iter().find(|(here, _)| *here == name).map_or(name, |(_, there)| there.to_string())
}

/// Something that is an ID everywhere.
fn plain(text: &str) -> String {
    let allowed = |c: char| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' };
    text.to_lowercase().chars().map(allowed).take(100).collect::<String>().trim_matches('-').to_string()
}

/// ID of what a program file or a package is. `Publisher.Name_hash!App` is one
/// of an application from the store.
pub fn id(program: Option<&str>, package: Option<&str>) -> String {
    if let Some((family, part)) = package.and_then(|p| p.split_once('!')) {
        let name = family.rsplit_once('_').map_or(family, |(name, _)| name);
        let part = if part.eq_ignore_ascii_case("app") { String::new() } else { format!("-{part}") };
        return elsewhere(plain(&format!("{name}{part}")));
    }
    let program = program.and_then(stem).filter(|s| !STARTERS.contains(&s.as_str()));
    match program {
        Some(program) => plain_unless_known(elsewhere(program)),
        None => plain(package.unwrap_or_default()),
    }
}

fn plain_unless_known(name: String) -> String {
    if NAMES.iter().any(|(_, there)| *there == name) { name } else { plain(&name) }
}

unsafe fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe { take(item.GetDisplayName(kind).ok()?) }
}

unsafe fn take(text: PWSTR) -> Option<String> {
    unsafe {
        let found = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        found.filter(|t| !t.is_empty())
    }
}

/// Every item with its name, the name in the list, and its program.
unsafe fn items() -> windows::core::Result<Vec<(String, String, Option<String>)>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let mut found = Vec::new();
        loop {
            let (mut next, mut count) = ([None], 0);
            let _ = all.Next(&mut next, Some(&mut count));
            let [Some(item)] = next else { break };
            let names = (name(&item, SIGDN_NORMALDISPLAY), name(&item, SIGDN_PARENTRELATIVEPARSING));
            let (Some(shown), Some(own)) = names else { continue };
            let target = item.cast::<IShellItem2>()?.GetString(&PKEY_Link_TargetParsingPath);
            found.push((shown, own, target.ok().and_then(|t| take(t))));
        }
        Ok(found)
    }
}

fn read(mut items: Vec<(String, String, Option<String>)>) -> BTreeMap<String, Entry> {
    // The same order every time, so that the same one gets a name first.
    items.sort();
    let mut found = BTreeMap::new();
    for (shown, item, target) in items {
        // Help, web pages and the like are in the list, too.
        let is_file = target.as_deref().is_some_and(|t| t.contains(['\\', '/']) && stem(t).is_none());
        let is_removal = shown.to_lowercase().contains("uninstall");
        let best = id(target.as_deref(), Some(&item));
        let id = if found.contains_key(&best) { plain(&item) } else { best };
        if id.is_empty() || found.contains_key(&id) {
            continue;
        }
        let app = Application {
            name: shown.chars().filter(|c| !c.is_control()).take(200).collect(),
            description: String::new(),
            icon: item.clone(),
            window_class: target.as_deref().and_then(stem).unwrap_or_default(),
            listed: !is_file && !is_removal,
        };
        found.insert(id, Entry { app, item });
    }
    found
}

fn entries() -> Entries {
    let mut known = KNOWN.lock().unwrap();
    if let Some((at, entries)) = &*known
        && at.elapsed() < FRESH
    {
        return entries.clone();
    }
    let items = on_shell_thread(|| unsafe { items() });
    let items = items.unwrap_or_else(|| Ok(Vec::new())).unwrap_or_else(|e| {
        tracing::warn!("cannot read the applications: {e}");
        Vec::new()
    });
    let entries = Arc::new(read(items));
    *known = Some((Instant::now(), entries.clone()));
    entries
}

pub fn installed() -> Applications {
    entries().iter().map(|(id, entry)| (id.clone(), entry.app.clone())).collect()
}

pub async fn launch(id: &str) -> Result<(), Failure> {
    let id = id.to_string();
    let work = move || {
        let entries = entries();
        let entry = entries.get(&id).ok_or_else(|| Failure::not_found(format!("no application {id:?}")))?;
        let what = format!(r"shell:AppsFolder\{}", entry.item);
        let started = on_shell_thread(move || disk::run(what.as_ref()));
        started.unwrap_or_else(|| Ok(())).map_err(|e| Failure::failed(format!("{id} was not started: {e}")))
    };
    tokio::task::spawn_blocking(work).await.map_err(Failure::failed)?
}

/// The picture of an application, with its type.
pub fn picture(icon: &str) -> Option<(&'static str, Vec<u8>)> {
    let what = HSTRING::from(format!(r"shell:AppsFolder\{icon}"));
    let (width, height, pixels) = on_shell_thread(move || unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&what, None::<&IBindCtx>).ok()?;
        let images: IShellItemImageFactory = item.cast().ok()?;
        let bitmap = images.GetImage(SIZE { cx: ICON_SIZE, cy: ICON_SIZE }, SIIGBF_ICONONLY).ok()?;
        let pixels = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        pixels
    })??;
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&pixels).ok()?;
    Some(("image/png", file))
}

/// Red, green, blue and alpha of a picture from the shell.
unsafe fn pixels(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut about = BITMAP::default();
        let size = size_of_val(&about) as i32;
        if GetObjectW(bitmap.into(), size, Some((&raw mut about).cast())) == 0 {
            return None;
        }
        let (width, height) = (about.bmWidth, about.bmHeight);
        if !(1..=512).contains(&width) || !(1..=512).contains(&height) {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // The first line at the top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let screen = GetDC(None);
        let place = Some(pixels.as_mut_ptr().cast());
        let lines = GetDIBits(screen, bitmap, 0, height as u32, place, &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        if lines != height {
            return None;
        }
        // Old icons have no transparency at all.
        let is_solid = pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for p in pixels.as_chunks_mut::<4>().0 {
            let alpha = if is_solid { 255 } else { u32::from(p[3]) };
            // The colours are already multiplied by it.
            let full = |c: u8| (u32::from(c) * 255 / alpha.max(1)).min(255) as u8;
            let [b, g, r] = [p[0], p[1], p[2]];
            p.copy_from_slice(&[full(r), full(g), full(b), alpha as u8]);
        }
        Some((width as u32, height as u32, pixels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_the_ids_that_remotes_use() {
        let of = |path: &str| id(Some(path), Some("x"));
        assert_eq!(of(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), "google-chrome");
        assert_eq!(of(r"C:\Program Files\VideoLAN\VLC\vlc.exe"), "vlc");
        assert_eq!(of(r"C:\Program Files\GIMP 2\bin\gimp-2.10.exe"), "gimp");
        assert_eq!(of(r"C:\a\Telegram.exe"), "org.telegram.desktop");
        assert_eq!(of(r"C:\a\My Tool.exe"), "my-tool");
        assert_eq!(id(Some(r"C:\Windows\System32\cmd.exe"), Some("Some.Prompt")), "some.prompt");
        assert_eq!(id(None, Some("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")), "spotify");
        let calculator = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert_eq!(id(None, Some(calculator)), "microsoft.windowscalculator");
    }

    #[test]
    fn two_with_one_program_stay_apart() {
        let item =
            |shown: &str, own: &str, target: &str| (shown.into(), own.into(), Some(target.to_string()));
        let found = read(vec![
            item("B", "own.b", r"C:\x\tool.exe"),
            item("A", "own.a", r"C:\x\tool.exe"),
            item("Help", "help", r"C:\x\help.chm"),
            item("Uninstall A", "u", r"C:\x\unins000.exe"),
        ]);
        assert_eq!(found["tool"].app.name, "A");
        assert_eq!(found["own.b"].app.name, "B");
        assert!(!found["help"].app.listed && !found["unins000"].app.listed && found["tool"].app.listed);
    }

    #[test]
    fn windows_has_applications_with_pictures() {
        let all = installed();
        assert!(all.len() > 3, "{:?}", all.keys());
        let picture = all.values().filter(|a| a.listed).find_map(|a| picture(&a.icon));
        assert!(picture.unwrap().1.starts_with(b"\x89PNG"));
    }
}
