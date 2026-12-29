//! Virtual mouse and keyboard in the kernel, through `/dev/uinput`.

use std::io;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode as Rel};

use super::{Event, Sink};

pub const DEVICE_NAME: &str = "RemoteAnything virtual input";

pub struct Uinput {
    device: VirtualDevice,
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
        Ok(Uinput { device })
    }
}

impl Sink for Uinput {
    fn emit(&mut self, frame: &[Event]) -> io::Result<()> {
        let events: Vec<InputEvent> = frame
            .iter()
            .map(|e| match *e {
                Event::Key(code, down) => InputEvent::new(EventType::KEY.0, code, down.into()),
                Event::Rel(axis, value) => InputEvent::new(EventType::RELATIVE.0, axis, value),
            })
            .collect();
        self.device.emit(&events)
    }
}
