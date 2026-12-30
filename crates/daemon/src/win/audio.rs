//! Volume of outputs and programs (Core Audio).

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use remoteanything_protocol::computer::{Audio, Sound};
use remoteanything_protocol::message::{Mute, Volume, VolumeChange};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{HANDLE, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, ERole, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eConsole,
    eMultimedia, eRender,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, Owned, PCWSTR, PWSTR, Result as Answer};

use super::with_com;
use crate::audio::State;
use crate::error::Failure;
use crate::process;

pub const OFFERED: bool = true;

/// Between two looks for changes, while somebody listens.
const PACE: Duration = Duration::from_millis(500);
/// How long the helper may take to change the output.
const SWITCH: Duration = Duration::from_secs(5);
/// Of names that are kept.
const MAX_NAMES: usize = 200;

/// Text that the system has made for its caller.
pub fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    let copy = String::from_utf16_lossy(unsafe { text.as_wide() });
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast())) };
    copy
}

fn clean(name: &str) -> String {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(200).collect();
    if name.is_empty() { "?".into() } else { name }
}

/// What sets the volume of one sound.
enum Knob {
    Output(IAudioEndpointVolume),
    Program(ISimpleAudioVolume),
}

impl Knob {
    fn level(&self) -> Answer<f32> {
        match self {
            // The scale that Windows shows.
            Knob::Output(k) => unsafe { k.GetMasterVolumeLevelScalar() },
            Knob::Program(k) => unsafe { k.GetMasterVolume() },
        }
    }

    fn muted(&self) -> Answer<bool> {
        let muted = match self {
            Knob::Output(k) => unsafe { k.GetMute() },
            Knob::Program(k) => unsafe { k.GetMute() },
        };
        muted.map(|m| m.as_bool())
    }

    fn volume(&self) -> Answer<Volume> {
        let level = (f64::from(self.level()?).clamp(0.0, 1.0) * 100.0).round() / 100.0;
        Ok(Volume { level, muted: self.muted()? })
    }

    fn change(&self, change: &VolumeChange) -> Answer<()> {
        let none = std::ptr::null::<GUID>();
        if change.level.is_some() || change.delta.is_some() {
            let level = level_after(self.level()?, change);
            match self {
                Knob::Output(k) => unsafe { k.SetMasterVolumeLevelScalar(level, none)? },
                Knob::Program(k) => unsafe { k.SetMasterVolume(level, none)? },
            }
        }
        if let Some(mute) = change.mute {
            let mute = match mute {
                Mute::On => true,
                Mute::Off => false,
                Mute::Toggle => !self.muted()?,
            };
            match self {
                Knob::Output(k) => unsafe { k.SetMute(mute, none)? },
                Knob::Program(k) => unsafe { k.SetMute(mute, none)? },
            }
        }
        Ok(())
    }
}

fn level_after(now: f32, change: &VolumeChange) -> f32 {
    let now = f64::from(now);
    change.level.unwrap_or(now + change.delta.unwrap_or(0.0)).clamp(0.0, 1.0) as f32
}

/// A sound with what changes it.
struct Found {
    sound: Sound,
    knob: Knob,
    /// Of a program.
    pid: u32,
}

struct System {
    devices: IMMDeviceEnumerator,
}

impl System {
    fn open() -> Answer<System> {
        with_com();
        Ok(System { devices: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? } })
    }

    /// The output in use.
    fn used(&self) -> Answer<IMMDevice> {
        unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }
    }

    fn outputs(&self) -> Answer<Vec<(IMMDevice, Found)>> {
        let used = self.used().and_then(|d| unsafe { d.GetId() }).map(take).unwrap_or_default();
        let list = unsafe { self.devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)? };
        let mut outputs = Vec::new();
        for i in 0..unsafe { list.GetCount()? } {
            // One may be unplugged meanwhile; the others still count.
            let one = || -> Answer<(IMMDevice, Found)> {
                let device = unsafe { list.Item(i)? };
                let id = take(unsafe { device.GetId()? });
                let knob = Knob::Output(unsafe { device.Activate(CLSCTX_ALL, None)? });
                let name =
                    unsafe { device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName) };
                let name = clean(&name.map(|n| n.to_string()).unwrap_or_default());
                let sound = Sound { active: id == used, id, name, volume: knob.volume()? };
                Ok((device, Found { sound, knob, pid: 0 }))
            };
            match one() {
                Ok(output) => outputs.push(output),
                Err(e) => tracing::debug!("sound output: {e}"),
            }
        }
        Ok(outputs)
    }

    /// Outputs and programs.
    fn sounds(&self) -> Answer<[Vec<Found>; 2]> {
        let (mut outputs, mut programs) = (Vec::new(), Vec::new());
        for (device, output) in self.outputs()? {
            match programs_of(&device, output.sound.active) {
                Ok(found) => programs.extend(found),
                Err(e) => tracing::debug!("programs of {}: {e}", output.sound.name),
            }
            outputs.push(output);
        }
        Ok([outputs, programs])
    }

    fn state(&self) -> Answer<State> {
        let [outputs, programs] = self.sounds()?.map(|l| l.into_iter().map(|f| f.sound).collect::<Vec<_>>());
        let volume = outputs.iter().find(|o| o.active).map(|o| o.volume);
        Ok(State { volume, audio: Audio { outputs, programs } })
    }
}

/// The programs that play there. On an output that is not in use, only those
/// that play right now: others have left an old entry behind.
fn programs_of(device: &IMMDevice, used: bool) -> Answer<Vec<Found>> {
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
    let list = unsafe { manager.GetSessionEnumerator()? };
    let mut programs = Vec::new();
    for i in 0..unsafe { list.GetCount()? } {
        let one = || -> Answer<Option<Found>> {
            let session: IAudioSessionControl2 = unsafe { list.GetSession(i)? }.cast()?;
            let state = unsafe { session.GetState()? };
            if state == AudioSessionStateExpired || !(used || state == AudioSessionStateActive) {
                return Ok(None);
            }
            // It contains the path of the program, which is nobody's business.
            let id = take(unsafe { session.GetSessionInstanceIdentifier()? });
            let id = Sha256::digest(id)[..8].iter().map(|b| format!("{b:02x}")).collect();
            let system = unsafe { session.IsSystemSoundsSession() } == S_OK;
            // An error if several programs share it. Then the first is given.
            let pid = if system { 0 } else { unsafe { session.GetProcessId() }.unwrap_or(0) };
            let name = if system {
                "System sounds".into()
            } else {
                let given = take(unsafe { session.GetDisplayName() }.unwrap_or(PWSTR::null()));
                // `@file,-1` stands for a text in that file.
                let given = Some(given).filter(|n| !n.trim().is_empty() && !n.starts_with('@'));
                clean(&given.or_else(|| program(pid).map(|p| title(&p))).unwrap_or_default())
            };
            let knob = Knob::Program(session.cast()?);
            let sound = Sound { id, name, volume: knob.volume()?, active: false };
            Ok(Some(Found { sound, knob, pid }))
        };
        match one() {
            Ok(program) => programs.extend(program),
            Err(e) => tracing::debug!("sound of a program: {e}"),
        }
    }
    Ok(programs)
}

fn open(pid: u32) -> Option<Owned<HANDLE>> {
    if pid == 0 {
        return None;
    }
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(|h| Owned::new(h)) }
}

/// The path of a running program.
fn program(pid: u32) -> Option<String> {
    let process = open(pid)?;
    let mut path = vec![0u16; 32 * 1024];
    let mut size = path.len() as u32;
    let into = PWSTR(path.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, into, &mut size) }.ok()?;
    Some(String::from_utf16_lossy(path.get(..size as usize)?))
}

/// What a program calls itself, else the name of its file.
fn title(path: &str) -> String {
    static KNOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(name) = known.get(path) {
        return name.clone();
    }
    let stem = || Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = description(path).filter(|n| !n.trim().is_empty()).unwrap_or_else(stem);
    if known.len() >= MAX_NAMES {
        known.clear();
    }
    known.insert(path.into(), name.clone());
    name
}

/// The description in a program file, such as "Google Chrome".
fn description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()) }.ok()?;
    described(&data)
}

/// The description in the version of a program file. Anybody can write such a
/// file, so no length in it is believed.
fn described(data: &[u8]) -> Option<String> {
    // In bytes for the languages, in characters for texts.
    let query = |what: &str, unit: usize| {
        let (mut found, mut length) = (std::ptr::null_mut::<c_void>(), 0u32);
        let ok =
            unsafe { VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(what), &mut found, &mut length) };
        ok.as_bool().then(|| part(data, found as usize, (length as usize).checked_mul(unit)?)).flatten()
    };
    let number = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let first = query("\\VarFileInfo\\Translation", 1)?.get(..4)?;
    let (language, page) = (number(first), number(&first[2..]));
    let text = query(&format!("\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription"), 2)?;
    let text: Vec<u16> =
        text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&text))
}

/// What lies at an address, if all of it is in `data`.
fn part(data: &[u8], address: usize, length: usize) -> Option<&[u8]> {
    let start = address.checked_sub(data.as_ptr() as usize)?;
    data.get(start..start.checked_add(length)?)
}

/// Core Audio waits for its service, so it does not belong on a thread of tokio.
async fn ask<T: Send + 'static>(
    work: impl FnOnce(&System) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let work = || {
        let system = System::open().map_err(|e| Failure::unavailable(format!("no sound system: {e}")))?;
        work(&system)
    };
    tokio::task::spawn_blocking(work).await.map_err(|_| Failure::failed("the sound system failed"))?
}

fn failed(e: windows::core::Error) -> Failure {
    Failure::failed(format!("the sound system refused: {e}"))
}

fn output(system: &System) -> Result<Knob, Failure> {
    let device = system.used().map_err(|_| Failure::unavailable("there is no sound output"))?;
    unsafe { device.Activate(CLSCTX_ALL, None) }.map(Knob::Output).map_err(failed)
}

/// Of the output in use.
pub async fn get() -> Result<Volume, Failure> {
    ask(|system| output(system)?.volume().map_err(failed)).await
}

pub async fn change(change: &VolumeChange) -> Result<Volume, Failure> {
    change.validate().map_err(Failure::bad_request)?;
    let change = change.clone();
    ask(move |system| {
        let knob = output(system)?;
        knob.change(&change).and_then(|()| knob.volume()).map_err(failed)
    })
    .await
}

pub async fn list() -> Result<Audio, Failure> {
    ask(|system| Ok(system.state().map_err(failed)?.audio)).await
}

pub async fn change_sound(id: &str, change: &VolumeChange) -> Result<Audio, Failure> {
    change.validate().map_err(Failure::bad_request)?;
    let (id, change) = (id.to_string(), change.clone());
    ask(move |system| {
        let found = system.sounds().map_err(failed)?.into_iter().flatten().find(|f| f.sound.id == id);
        let found = found.ok_or_else(|| Failure::not_found("this sound has ended"))?;
        found.knob.change(&change).map_err(failed)?;
        Ok(system.state().map_err(failed)?.audio)
    })
    .await
}

pub async fn use_output(id: &str) -> Result<Audio, Failure> {
    let wanted = id.to_string();
    let known = ask(move |system| {
        Ok(system.outputs().map_err(failed)?.iter().any(|(_, output)| output.sound.id == wanted))
    });
    if !known.await? {
        return Err(Failure::not_found("there is no such output"));
    }
    let refused = |e: &dyn std::fmt::Display| {
        tracing::warn!("the output was not changed: {e}");
        Failure::failed("the output was not changed")
    };
    let agent = std::env::current_exe().map_err(|e| refused(&e))?;
    let helper = [&agent.to_string_lossy(), "--use-output", id];
    process::run(&helper, SWITCH).await.map_err(|e| refused(&e))?;
    let audio = list().await?;
    if !audio.outputs.iter().any(|o| o.id == id && o.active) {
        return Err(refused(&"Windows uses another one"));
    }
    Ok(audio)
}

/// What the helper process does. If Windows ever changes what `choose` relies
/// on, only the helper crashes, and the agent says that it did not work.
pub fn switch_output(id: &str) -> Answer<()> {
    with_com();
    // Calls keep the output that was chosen for them.
    [eConsole, eMultimedia].into_iter().try_for_each(|role| choose(id, role))
}

/// `IPolicyConfig`, which the settings of Windows use. There is no documented
/// way to choose an output, but this one has been the same since Windows 7.
fn choose(id: &str, role: ERole) -> Answer<()> {
    const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    /// After the three of `IUnknown` and ten others.
    const SET_DEFAULT_ENDPOINT: usize = 13;
    type SetDefaultEndpoint = unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT;

    let id = HSTRING::from(id);
    unsafe {
        let client: IUnknown = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
        let mut config = std::ptr::null_mut::<c_void>();
        client.query(&CONFIG, &mut config).ok()?;
        // Releases it at the end.
        let config = IUnknown::from_raw(config);
        let this = config.as_raw();
        let table = *this.cast::<*const *const c_void>();
        let set = std::mem::transmute::<*const c_void, SetDefaultEndpoint>(*table.add(SET_DEFAULT_ENDPOINT));
        set(this, PCWSTR(id.as_ptr()), role).ok()
    }
}

/// Whether a program is the one that a media player calls itself. That is
/// `Spotify.exe` or `Chrome`, or the ID of an app from the store.
fn is_app(pid: u32, app: &str) -> bool {
    let file = |path: &str| {
        let name = path.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
        name.strip_suffix(".exe").unwrap_or(&name).to_string()
    };
    if program(pid).is_some_and(|path| file(&path) == file(app)) {
        return true;
    }
    let Some(process) = open(pid) else { return false };
    let mut id = [0u16; 256];
    let mut size = id.len() as u32;
    let into = PWSTR(id.as_mut_ptr());
    let known = unsafe { GetApplicationUserModelId(*process, &mut size, Some(into)) }.is_ok();
    // The length includes the zero at the end.
    let id = id.get(..(size as usize).saturating_sub(1)).unwrap_or_default();
    known && String::from_utf16_lossy(id).eq_ignore_ascii_case(app)
}

/// The volume of a media player in the mixer, if it plays something.
pub async fn player(app: &str, change: Option<VolumeChange>) -> Result<Option<f64>, Failure> {
    let app = app.to_string();
    ask(move |system| {
        let [_, programs] = system.sounds().map_err(failed)?;
        let own = programs.into_iter().filter(|p| is_app(p.pid, &app));
        let mut level = None;
        for program in own {
            if let Some(change) = &change {
                program.knob.change(change).map_err(failed)?;
            }
            let now = program.knob.volume().map_err(failed)?.level;
            level = Some(level.map_or(now, |l: f64| l.max(now)));
        }
        Ok(level)
    })
    .await
}

/// Reports changes until the sound system ends. Looks again and again: that is
/// cheap, and only happens while somebody listens.
pub async fn follow(sender: &watch::Sender<Option<State>>) {
    loop {
        let new = match ask(|system| system.state().map_err(failed)).await {
            Ok(state) => Some(state),
            Err(e) => return tracing::debug!("{e}"),
        };
        sender.send_if_modified(|old| {
            let changed = *old != new;
            *old = new;
            changed
        });
        tokio::time::sleep(PACE).await;
    }
}

#[cfg(test)]
mod tests {
    use remoteanything_protocol::message::ErrorCode;

    use super::*;

    #[test]
    fn stays_between_silent_and_full() {
        let by = |now, delta| level_after(now, &VolumeChange { delta: Some(delta), ..Default::default() });
        assert_eq!((by(0.5, 0.25), by(0.9, 0.5), by(0.1, -0.5)), (0.75, 1.0, 0.0));
        assert_eq!(level_after(0.5, &VolumeChange { level: Some(0.25), ..Default::default() }), 0.25);
    }

    #[test]
    fn names_programs() {
        let me = std::process::id();
        let path = program(me).unwrap();
        assert_eq!(Path::new(&path), std::env::current_exe().unwrap());
        // A test has no description.
        assert_eq!(title(&path), Path::new(&path).file_stem().unwrap().to_str().unwrap());
        let explorer = format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap());
        assert_eq!(title(&explorer), "Windows Explorer");
        assert!(description("C:\\no such file.exe").is_none() && program(0).is_none());
        let file = Path::new(&path).file_name().unwrap().to_str().unwrap().to_uppercase();
        assert!(is_app(me, &file) && is_app(me, file.trim_end_matches(".EXE")));
        assert!(!is_app(me, "Spotify.exe") && !is_app(0, ""));
    }

    /// A file can claim any length.
    #[test]
    fn a_forged_description_reads_nothing_else() {
        let file = HSTRING::from(format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap()));
        let size = unsafe { GetFileVersionInfoSizeW(&file, None) };
        let mut data = vec![0u8; size as usize];
        unsafe { GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()) }.unwrap();
        assert_eq!(described(&data).unwrap(), "Windows Explorer");
        // Before the name of a value is its kind, and before that its length.
        for (name, length) in [("FileDescription", u16::MAX), ("FileDescription", 0), ("Translation", 1)] {
            let key: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let at = data.windows(key.len()).position(|w| w == key).unwrap() - 4;
            let mut forged = data.clone();
            forged[at..at + 2].copy_from_slice(&length.to_le_bytes());
            let read = described(&forged).unwrap_or_default();
            assert!(read.is_empty() || read == "Windows Explorer", "{name} {length}: {read:?}");
        }
        let start = data.as_ptr() as usize;
        assert_eq!(part(&data, start + 2, 4), Some(&data[2..6]));
        assert!(part(&data, start, data.len()).is_some() && part(&data, start, data.len() + 1).is_none());
        assert!(part(&data, start + data.len(), 1).is_none() && part(&data, start - 1, 1).is_none());
        assert!(part(&data, 0, 1).is_none() && part(&data, start + 1, usize::MAX).is_none());
    }

    /// Computers without a sound card also get here, so little is certain.
    #[tokio::test]
    async fn answers_with_and_without_an_output() {
        let audio = list().await.unwrap();
        let used = audio.outputs.iter().find(|o| o.active);
        println!("{} outputs, {} programs", audio.outputs.len(), audio.programs.len());
        match (get().await, used) {
            (Ok(volume), Some(used)) => assert_eq!(volume, used.volume),
            (Err(e), None) => assert_eq!(e.code, ErrorCode::Unavailable),
            other => panic!("{other:?}"),
        }
        let half = VolumeChange { level: Some(0.5), ..Default::default() };
        assert_eq!(change_sound("no such", &half).await.unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(use_output("no such").await.unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(change(&VolumeChange::default()).await.unwrap_err().code, ErrorCode::BadRequest);
        assert_eq!(player("no such.exe", None).await.unwrap(), None);
        if used.is_some() {
            // The volume of this test alone; whoever uses the computer hears nothing.
            ask(move |system| {
                let used = system.used().map_err(failed)?;
                let manager: IAudioSessionManager2 =
                    unsafe { used.Activate(CLSCTX_ALL, None) }.map_err(failed)?;
                let own =
                    unsafe { manager.GetSimpleAudioVolume(None, 0) }.map(Knob::Program).map_err(failed)?;
                let before = own.volume().map_err(failed)?;
                own.change(&half).map_err(failed)?;
                assert_eq!(own.volume().map_err(failed)?, Volume { level: 0.5, ..before });
                own.change(&VolumeChange { level: Some(before.level), ..Default::default() }).map_err(failed)
            })
            .await
            .unwrap();
        }
    }

    #[test]
    fn finds_the_switch_for_outputs() {
        with_com();
        // There is no such output, so nothing changes, but the answer shows that
        // the call arrives where it should.
        let answer = choose("{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}", eMultimedia);
        println!("{answer:?}");
        assert!(answer.is_err());
    }

    #[tokio::test]
    async fn reports_the_first_state() {
        let (sender, mut receiver) = watch::channel(None);
        tokio::select! {
            () = follow(&sender) => panic!("the sound system ended"),
            state = receiver.wait_for(Option::is_some) => assert!(state.is_ok()),
        }
    }
}
