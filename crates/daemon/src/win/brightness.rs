//! Brightness of a built-in screen. WMI knows it, and is asked the way scripts
//! do. Monitors on a cable do not take part in that.

use futures_util::Stream;
use windows::Win32::System::Com::{
    CoGetObject, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPPARAMS, IDispatch,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, HSTRING, PCWSTR, Result as Answer};

use super::with_com;
use crate::error::Failure;

/// Never quite dark, or nobody could find the way back.
const LEAST: f64 = 0.01;
const SCREENS: &str = "root\\wmi";

/// Something of WMI: a service, a list or an object.
struct Object(IDispatch);

impl Object {
    fn service(namespace: &str) -> Answer<Object> {
        let name = HSTRING::from(format!("winmgmts:{{impersonationLevel=impersonate}}!\\\\.\\{namespace}"));
        unsafe { CoGetObject(&name, None) }.map(Object)
    }

    /// Reads a property or calls a method.
    fn get(&self, name: &str, args: &[VARIANT]) -> Answer<VARIANT> {
        const NEUTRAL: u32 = 0;
        let name = HSTRING::from(name);
        // The last one comes first.
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let given = DISPPARAMS {
            rgvarg: args.as_mut_ptr(),
            cArgs: args.len() as u32,
            rgdispidNamedArgs: std::ptr::null_mut(),
            cNamedArgs: 0,
        };
        let how = DISPATCH_FLAGS(DISPATCH_METHOD.0 | DISPATCH_PROPERTYGET.0);
        let (mut id, mut result) = (0, VARIANT::default());
        unsafe {
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, NEUTRAL, &mut id)?;
            self.0.Invoke(id, &GUID::zeroed(), NEUTRAL, how, &given, Some(&mut result), None, None)?;
        }
        Ok(result)
    }

    /// The first one that the query finds, an error if there is none.
    fn first(&self, query: &str) -> Answer<Object> {
        let list = Object(IDispatch::try_from(&self.get("ExecQuery", &[query.into()])?)?);
        Ok(Object(IDispatch::try_from(&list.get("ItemIndex", &[0.into()])?)?))
    }
}

/// In percent.
fn read(screens: &Object) -> Answer<i32> {
    let screen = screens.first("SELECT * FROM WmiMonitorBrightness WHERE Active = TRUE")?;
    i32::try_from(&screen.get("CurrentBrightness", &[])?)
}

fn write(screens: &Object, percent: i32) -> Answer<()> {
    let screen = screens.first("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")?;
    // At once, that is within 0 seconds.
    screen.get("WmiSetBrightness", &[0.into(), percent.into()]).map(|_| ())
}

/// WMI may take a while.
async fn ask<T: Send + 'static>(
    work: impl FnOnce(&Object) -> Answer<T> + Send + 'static,
) -> Result<T, Failure> {
    let work = || {
        with_com();
        work(&Object::service(SCREENS)?)
    };
    let answer = tokio::task::spawn_blocking(work).await.map_err(Failure::failed)?;
    answer.map_err(|e| {
        tracing::debug!("brightness: {e}");
        Failure::unavailable("this computer has no screen whose brightness Windows can change")
    })
}

fn wanted(now: i32, level: Option<f64>, delta: Option<f64>) -> i32 {
    let level = level.unwrap_or(f64::from(now) / 100.0 + delta.unwrap_or(0.0)).clamp(LEAST, 1.0);
    (level * 100.0).round() as i32
}

pub async fn get() -> Result<f64, Failure> {
    Ok((f64::from(ask(read).await?) / 100.0).clamp(0.0, 1.0))
}

pub async fn set(level: Option<f64>, delta: Option<f64>) -> Result<(), Failure> {
    ask(move |screens| write(screens, wanted(read(screens)?, level, delta))).await
}

/// Changes by others are not reported.
pub async fn changes() -> Option<impl Stream<Item = ()> + Send + Unpin> {
    None::<futures_util::stream::Empty<()>>
}

#[cfg(test)]
mod tests {
    use remoteanything_protocol::message::ErrorCode;
    use windows::core::BSTR;

    use super::*;

    #[test]
    fn asks_wmi() {
        with_com();
        let service = Object::service("root\\cimv2").unwrap();
        let computer = service.first("SELECT * FROM Win32_ComputerSystem").unwrap();
        let name = BSTR::try_from(&computer.get("Name", &[]).unwrap()).unwrap().to_string();
        assert!(name.eq_ignore_ascii_case(&std::env::var("COMPUTERNAME").unwrap()), "{name}");
        assert!(computer.get("NoSuchThing", &[]).is_err());
        assert!(service.first("SELECT * FROM Win32_ComputerSystem WHERE Name = '?'").is_err());
    }

    #[tokio::test]
    async fn reads_it_or_says_why_not() {
        match get().await {
            Ok(level) => assert!((0.0..=1.0).contains(&level)),
            Err(e) => assert_eq!(e.code, ErrorCode::Unavailable),
        }
    }

    #[test]
    fn never_quite_dark() {
        assert_eq!((wanted(50, None, Some(0.05)), wanted(50, Some(0.3), None)), (55, 30));
        assert_eq!(
            (wanted(5, None, Some(-0.5)), wanted(5, Some(0.0), None), wanted(90, None, Some(1.0))),
            (1, 1, 100)
        );
    }
}
