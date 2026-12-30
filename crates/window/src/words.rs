//! What the icon and the notification say. The window has its words in page.js.

pub struct Words {
    pub pair: &'static str,
    pub pause: &'static str,
    pub go_on: &'static str,
    pub quit: &'static str,
    pub running: &'static str,
    pub paused: &'static str,
    #[cfg(target_os = "linux")]
    pub open: &'static str,
    pub asks: fn(&str) -> String,
}

const CZECH: Words = Words {
    pair: "Připojit telefon",
    pause: "Pozastavit",
    go_on: "Pokračovat",
    quit: "Ukončit",
    running: "Běží, připojené telefony: ",
    paused: "Pozastaveno, telefony nic neovládají",
    #[cfg(target_os = "linux")]
    open: "Otevřít",
    asks: |name| format!("„{name}“ se chce připojit"),
};

const ENGLISH: Words = Words {
    pair: "Connect a phone",
    pause: "Pause",
    go_on: "Resume",
    quit: "Quit",
    running: "Running, connected phones: ",
    paused: "Paused, phones control nothing",
    #[cfg(target_os = "linux")]
    open: "Open",
    asks: |name| format!("“{name}” wants to connect"),
};

/// `cs` or `en`, as the system is set.
pub fn language() -> &'static str {
    let system = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    if system == "cs" || system.starts_with("cs-") || system.starts_with("cs_") { "cs" } else { "en" }
}

pub fn words() -> &'static Words {
    if language() == "cs" { &CZECH } else { &ENGLISH }
}
