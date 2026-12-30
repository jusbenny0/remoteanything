//! Virtual mouse and keyboard in the kernel, through `/dev/uinput`.

use std::io;

use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode as Abs, AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode as Rel,
    UinputAbsSetup,
};

use super::{Event, Sink};

pub const DEVICE_NAME: &str = "RemoteAnything virtual input";
pub const PLACES_NAME: &str = "RemoteAnything virtual pointer";

pub struct Uinput {
    device: VirtualDevice,
    /// Of its own, because no mouse has both kinds of axes.
    places: VirtualDevice,
}

impl Uinput {
    pub fn create() -> io::Result<Uinput> {
        // Everything the protocol can name: the keyboard range and mouse buttons.
        let keys: AttributeSet<KeyCode> = (1..=248).chain(0x110..=0x116).map(KeyCode).collect();
        let axes: AttributeSet<Rel> = [
            Rel::REL_X,
            Rel::REL_Y,
            Rel::REL_WHEEL,
            Rel::REL_HWHEEL,
            Rel::REL_WHEEL_HI_RES,
            Rel::REL_HWHEEL_HI_RES,
        ]
        .into_iter()
        .collect();
        let device = VirtualDevice::builder()?
            .name(DEVICE_NAME)
            .with_keys(&keys)?
            .with_relative_axes(&axes)?
            .build()?;
        let far = AbsInfo::new(0, 0, super::FAR, 0, 0, 0);
        let places = VirtualDevice::builder()?
            .name(PLACES_NAME)
            // A button makes it a mouse for the desktop, like that of a virtual
            // machine. It is never pressed.
            .with_keys(&AttributeSet::from_iter([KeyCode::BTN_LEFT]))?
            .with_absolute_axis(&UinputAbsSetup::new(Abs::ABS_X, far))?
            .with_absolute_axis(&UinputAbsSetup::new(Abs::ABS_Y, far))?
            .build()?;
        Ok(Uinput { device, places })
    }
}

impl Sink for Uinput {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
        let events: Vec<InputEvent> = frame
            .iter()
            .map(|e| match *e {
                Event::Key(code, down) => InputEvent::new(EventType::KEY.0, code, down.into()),
                Event::Abs(axis, value) => InputEvent::new(EventType::ABSOLUTE.0, axis, value),
                Event::Rel(axis, value) => InputEvent::new(EventType::RELATIVE.0, axis, value),
            })
            .collect();
        // A frame never mixes the two.
        let is_place = matches!(frame.first(), Some(Event::Abs(..)));
        if is_place { self.places.emit(&events) } else { self.device.emit(&events) }
    }
}
