//! The icon next to the clock: a click opens the window, the menu connects a
//! phone, pauses and quits. It only watches the agent. Without a place for icons
//! everything else works the same.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use remoteanything_local::Dirs;
use tokio::sync::mpsc;

use crate::only::{Only, Wish};
use crate::words::{Words, words};
use crate::{agent, system};

const LOOK: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    Open,
    Pair,
    /// Pauses, or goes on.
    Pause,
    Quit,
}

/// Connected phones, or `None` when the agent does not run.
type Phones = Option<usize>;

fn tip(phones: Phones, words: &Words) -> String {
    phones.map_or_else(|| words.paused.into(), |n| format!("{}{n}", words.running))
}

/// The window is a process of its own, so nothing here waits for it.
fn open(root: Option<&PathBuf>, pair: bool) -> Result<()> {
    let mut command = tokio::process::Command::new(system::own()?);
    if let Some(root) = root {
        command.arg("--root").arg(root);
    }
    if pair {
        command.arg("--pair");
    }
    command.spawn()?;
    Ok(())
}

pub async fn run(dirs: Dirs, root: Option<PathBuf>) -> Result<()> {
    let Some(only) = Only::claim(&dirs, "tray", Wish::Show)? else { return Ok(()) };
    let (sender, mut commands) = mpsc::unbounded_channel();
    // On Windows this is what the login starts. On Linux systemd starts both.
    #[cfg(windows)]
    if agent::status(&dirs).await.is_none() {
        let _ = system::start().await;
    }
    let mut phones = agent::status(&dirs).await.map(|s| s.connected_devices);
    let mut icon = icon::Icon::new(phones, sender).await?;
    loop {
        if let Ok(command) = tokio::time::timeout(LOOK, commands.recv()).await {
            let done = match command {
                Some(Command::Open) => open(root.as_ref(), false),
                Some(Command::Pair) => open(root.as_ref(), true),
                Some(Command::Pause) if phones.is_some() => agent::quit(&dirs).await,
                Some(Command::Pause) => system::start().await,
                Some(Command::Quit) | None => {
                    if phones.is_some() {
                        agent::quit(&dirs).await?;
                    }
                    return Ok(());
                }
            };
            if let Err(e) = done {
                eprintln!("remoteanything: {e:#}");
            }
        }
        if only.wish() == Some(Wish::Quit) {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        system::renew();
        let now = agent::status(&dirs).await.map(|s| s.connected_devices);
        if now != phones {
            phones = now;
            icon.show(phones).await;
        }
    }
}

#[cfg(target_os = "linux")]
mod icon {
    use anyhow::Result;
    use ksni::menu::{MenuItem, StandardItem};
    use ksni::{Handle, ToolTip, TrayMethods};
    use tokio::sync::mpsc::UnboundedSender;

    use super::{Command, Phones, tip, words};

    pub struct Icon(Handle<Shown>);

    /// The name of the icon, if it is installed where the panel looks for it.
    fn named(phones: Phones) -> Option<&'static str> {
        let running = phones.is_some();
        let name = if running { "remoteanything-symbolic" } else { "remoteanything-paused-symbolic" };
        let set = |name: &str| std::env::var(name).ok().filter(|dirs| !dirs.is_empty());
        let own = set("XDG_DATA_HOME").or_else(|| Some(set("HOME")? + "/.local/share"));
        let shared = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let file = format!("icons/hicolor/symbolic/apps/{name}.svg");
        let there = |dir: &str| std::path::Path::new(dir).join(&file).exists();
        (own.iter().any(|dir| there(dir)) || shared.split(':').any(there)).then_some(name)
    }

    struct Shown {
        phones: Phones,
        commands: UnboundedSender<Command>,
    }

    impl Icon {
        /// Waits in the background for a panel that is not there yet.
        pub async fn new(phones: Phones, commands: UnboundedSender<Command>) -> Result<Icon> {
            Ok(Icon(Shown { phones, commands }.assume_sni_available(true).spawn().await?))
        }

        pub async fn show(&mut self, phones: Phones) {
            self.0.update(|shown| shown.phones = phones).await;
        }
    }

    impl ksni::Tray for Shown {
        fn id(&self) -> String {
            "remoteanything".into()
        }

        fn title(&self) -> String {
            "RemoteAnything".into()
        }

        /// One the panel paints in its own color.
        fn icon_name(&self) -> String {
            named(self.phones).unwrap_or_default().into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            // Plasma prefers the picture, so it only gets one or the other.
            if named(self.phones).is_some() {
                return Vec::new();
            }
            let draw = |size: usize| {
                let mut data = crate::icon::draw(size, self.phones.is_some(), crate::icon::Look::Square);
                // It wants the opacity first.
                data.chunks_exact_mut(4).for_each(|point| point.rotate_right(1));
                ksni::Icon { width: size as i32, height: size as i32, data }
            };
            [22, 32, 48, 64].map(draw).into()
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: "RemoteAnything".into(),
                description: tip(self.phones, words()),
                ..ToolTip::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.commands.send(Command::Open);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let words = words();
            let item = |label: &str, command: Command| {
                let activate = Box::new(move |shown: &mut Shown| {
                    let _ = shown.commands.send(command);
                });
                StandardItem { label: label.into(), activate, ..StandardItem::default() }.into()
            };
            let pause = if self.phones.is_some() { words.pause } else { words.go_on };
            vec![
                item(words.pair, Command::Pair),
                item(pause, Command::Pause),
                item(words.quit, Command::Quit),
            ]
        }
    }
}

#[cfg(windows)]
mod icon {
    use std::sync::mpsc;

    use anyhow::{Context, Result};
    use tokio::sync::mpsc::UnboundedSender;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{
        Icon as Picture, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };
    use windows_registry::CURRENT_USER;

    use super::{Command, Phones, tip, words};
    use crate::icon::Look;

    /// The icon belongs to a thread, which hears about changes from here.
    pub struct Icon(mpsc::Sender<Phones>);

    impl Icon {
        pub async fn new(phones: Phones, commands: UnboundedSender<Command>) -> Result<Icon> {
            let (changes, changed) = mpsc::channel();
            std::thread::spawn(move || {
                if let Err(e) = serve(phones, commands, &changed) {
                    eprintln!("remoteanything: no icon: {e:#}");
                }
            });
            Ok(Icon(changes))
        }

        pub async fn show(&mut self, phones: Phones) {
            let _ = self.0.send(phones);
        }
    }

    /// As the taskbar is, which has a setting of its own.
    fn look() -> Look {
        let themes = CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let light = themes.and_then(|key| key.get_u32("SystemUsesLightTheme")).unwrap_or(0);
        if light == 0 { Look::White } else { Look::Black }
    }

    fn picture(phones: Phones, look: Look) -> Result<Picture> {
        Ok(Picture::from_rgba(crate::icon::draw(32, phones.is_some(), look), 32, 32)?)
    }

    fn serve(
        mut phones: Phones,
        commands: UnboundedSender<Command>,
        changed: &mpsc::Receiver<Phones>,
    ) -> Result<()> {
        let words = words();
        let label = |phones: Phones| if phones.is_some() { words.pause } else { words.go_on };
        let pair = MenuItem::new(words.pair, true, None);
        let pause = MenuItem::new(label(phones), true, None);
        let quit = MenuItem::new(words.quit, true, None);
        let menu = Menu::new();
        menu.append_items(&[&pair, &pause, &quit])?;

        let ids = [
            (pair.id().clone(), Command::Pair),
            (pause.id().clone(), Command::Pause),
            (quit.id().clone(), Command::Quit),
        ];
        let chosen = commands.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some((_, command)) = ids.iter().find(|(id, _)| *id == event.id) {
                let _ = chosen.send(*command);
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |event| {
            let up = MouseButtonState::Up;
            if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state, .. } if button_state == up)
            {
                let _ = commands.send(Command::Open);
            }
        }));
        let mut shown = look();
        let icon: TrayIcon = TrayIconBuilder::new()
            .with_tooltip(tip(phones, words))
            .with_icon(picture(phones, shown)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .context("the taskbar takes no icon")?;
        loop {
            wait_for_messages();
            let now = look();
            if now != shown {
                shown = now;
                icon.set_icon(Some(picture(phones, shown)?))?;
            }
            match changed.try_recv() {
                Ok(changed) => {
                    phones = changed;
                    icon.set_icon(Some(picture(phones, shown)?))?;
                    icon.set_tooltip(Some(tip(phones, words)))?;
                    pause.set_text(label(phones));
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            }
        }
    }

    /// Lets the icon and its menu react, at least once a second.
    #[allow(unsafe_code)]
    fn wait_for_messages() {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
            QS_ALLINPUT, TranslateMessage,
        };
        let mut message = MSG::default();
        // SAFETY: plain calls for the messages of this thread; `message` outlives them.
        unsafe {
            MsgWaitForMultipleObjectsEx(None, 1000, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// The same on Windows. The installer registers the name with the entry in Start.
#[cfg(windows)]
pub async fn notify(name: &str, click: impl FnOnce() + Send + 'static) -> Result<()> {
    use tauri_winrt_notification::{Duration, Toast};
    let click = std::sync::Mutex::new(Some(click));
    Toast::new("RemoteAnything")
        .title("RemoteAnything")
        .text1(&(words().asks)(name))
        .duration(Duration::Long)
        .on_activated(move |_| {
            if let Some(click) = click.lock().unwrap().take() {
                click();
            }
            Ok(())
        })
        .show()?;
    Ok(())
}

/// Says that a phone asks while no window is open. `click` runs when a person
/// opens the notification.
#[cfg(target_os = "linux")]
pub async fn notify(name: &str, click: impl FnOnce() + Send + 'static) -> Result<()> {
    use std::collections::HashMap;

    use futures_util::StreamExt;
    use zbus::zvariant::Value;

    const PLACE: &str = "org.freedesktop.Notifications";
    let words = words();
    let bus = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new(&bus, PLACE, "/org/freedesktop/Notifications", PLACE).await?;
    // Before it is shown, or a quick click would be missed.
    let mut clicks = proxy.receive_signal("ActionInvoked").await?;
    // The server may read the text as markup.
    let text = (words.asks)(name).replace('&', "&amp;").replace('<', "&lt;");
    let actions = ["default", words.open];
    let hints: HashMap<&str, Value> =
        HashMap::from([("urgency", Value::U8(1)), ("desktop-entry", Value::from("remoteanything"))]);
    // As long as the code can be valid.
    let shown =
        ("RemoteAnything", 0u32, "remoteanything", "RemoteAnything", &text, &actions[..], hints, 120_000i32);
    let number: u32 = proxy.call("Notify", &shown).await?;
    tokio::spawn(async move {
        let _bus = bus;
        while let Some(signal) = clicks.next().await {
            if signal.body().deserialize::<(u32, String)>().is_ok_and(|(n, _)| n == number) {
                return click();
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_tells_the_state() {
        crate::words::language();
        assert_eq!(tip(Some(2), words()), format!("{}2", words().running));
        assert_eq!(tip(None, words()), words().paused);
    }
}
