//! A HID device that is not there: the kernel's `uhid`, through which BlueZ brings gamepads that save
//! energy. It says that it is one of Bluetooth, but there are no radios. Only for root.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::device::Shared;

const BLUETOOTH: u16 = 5;

/// The kinds of events, from `linux/uhid.h`, as is where things are in them.
const DESTROY: u32 = 1;
const OUTPUT: u32 = 6;
const FEATURE_ASKED: u32 = 9;
const FEATURE_ANSWER: u32 = 10;
const CREATE: u32 = 11;
const INPUT: u32 = 12;
const REPORT_WRITTEN: u32 = 13;
const REPORT_WRITTEN_ANSWER: u32 = 14;

/// The most data in an event.
const DATA: usize = 4096;
/// The largest event.
const EVENT: usize = 4 + 128 + 64 + 64 + 2 + 2 + 4 * 4 + DATA;
/// "Input/output error".
const FAILED: u16 = 5;

/// What the device says of itself.
pub struct About {
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
    pub name: String,
    /// The address of its radio.
    pub address: String,
    pub descriptor: Vec<u8>,
}

/// A gamepad that is connected until this is dropped.
pub struct Uhid {
    events: File,
    gone: Arc<AtomicBool>,
}

impl Uhid {
    pub fn connect(about: &About, device: Shared) -> io::Result<Self> {
        let mut events = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/uhid")?;
        events.write_all(&about.create())?;
        let gone = Arc::new(AtomicBool::new(false));

        let (mut asked, listened, to_ask) =
            (events.try_clone()?, device.clone(), Arc::clone(&gone));
        thread::spawn(move || {
            let mut event = vec![0; EVENT];
            while !to_ask.load(Ordering::Relaxed) {
                let Ok(read) = asked.read(&mut event) else {
                    return;
                };
                if let Some(answer) = answer(&event[..read], &listened)
                    && asked.write_all(&answer).is_err()
                {
                    return;
                }
            }
        });
        let (mut reports, to_report) = (events.try_clone()?, Arc::clone(&gone));
        thread::spawn(move || {
            while !to_report.load(Ordering::Relaxed) {
                if let Some(report) = device.lock().next_report() {
                    // The driver may not listen yet.
                    let _ = reports.write_all(&input(&report));
                }
                thread::sleep(device.pace());
            }
        });
        Ok(Self { events, gone })
    }
}

impl Drop for Uhid {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Relaxed);
        let _ = self.events.write_all(&DESTROY.to_ne_bytes());
    }
}

impl About {
    fn create(&self) -> Vec<u8> {
        let mut event = CREATE.to_ne_bytes().to_vec();
        for (text, size) in [(&*self.name, 128), ("", 64), (&*self.address, 64)] {
            let end = event.len() + size;
            event.extend(text.bytes().take(size - 1));
            event.resize(end, 0);
        }
        event.extend(length(&self.descriptor));
        event.extend(BLUETOOTH.to_ne_bytes());
        for number in [self.vendor, self.product, self.version, 0] {
            event.extend(u32::from(number).to_ne_bytes());
        }
        event.extend(&self.descriptor);
        event
    }
}

fn length(data: &[u8]) -> [u8; 2] {
    u16::try_from(data.len()).unwrap_or(0).to_ne_bytes()
}

fn input(report: &[u8]) -> Vec<u8> {
    let mut event = INPUT.to_ne_bytes().to_vec();
    event.extend(length(report));
    event.extend(report);
    event
}

/// What the kernel gets for an event, if it waits for something.
fn answer(event: &[u8], device: &Shared) -> Option<Vec<u8>> {
    let bytes = |at: usize, size: usize| event.get(at..at + size);
    let short = |at| {
        Some(usize::from(u16::from_ne_bytes(
            bytes(at, 2)?.try_into().ok()?,
        )))
    };
    let kind = u32::from_ne_bytes(bytes(0, 4)?.try_into().ok()?);
    match kind {
        OUTPUT => {
            device.lock().told(bytes(4, short(4 + DATA)?)?);
            None
        }
        FEATURE_ASKED => {
            let feature = device.lock().model.feature(*event.get(8)?);
            let mut answer = FEATURE_ANSWER.to_ne_bytes().to_vec();
            answer.extend(bytes(4, 4)?);
            let error = if feature.is_some() { 0 } else { FAILED };
            answer.extend(error.to_ne_bytes());
            let feature = feature.unwrap_or_default();
            answer.extend(length(&feature));
            answer.extend(feature);
            Some(answer)
        }
        REPORT_WRITTEN => {
            device.lock().told(bytes(12, short(10)?)?);
            let mut answer = REPORT_WRITTEN_ANSWER.to_ne_bytes().to_vec();
            answer.extend(bytes(4, 4)?);
            answer.extend([0, 0]);
            Some(answer)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Held, Model};

    struct Echo;

    impl Model for Echo {
        fn report(&mut self, _: &Held) -> Vec<u8> {
            vec![1]
        }

        fn feature(&mut self, id: u8) -> Option<Vec<u8>> {
            (id == 5).then(|| vec![5, 6, 7])
        }

        fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
            vec![data.to_vec()]
        }
    }

    #[test]
    fn what_the_kernel_asks_for_is_answered() {
        let device = Shared::new(Box::new(Echo), false);
        let asked = |id: u8| {
            let mut event = FEATURE_ASKED.to_ne_bytes().to_vec();
            event.extend([9, 0, 0, 0, id, 0]);
            answer(&event, &device)
        };
        assert_eq!(asked(5).unwrap()[4..], [9, 0, 0, 0, 0, 0, 3, 0, 5, 6, 7]);
        assert_eq!(asked(4).unwrap()[4..], [9, 0, 0, 0, 5, 0, 0, 0]);

        let mut told = OUTPUT.to_ne_bytes().to_vec();
        told.extend([3, 4]);
        told.resize(4 + DATA, 0);
        told.extend([2, 0, 1]);
        assert_eq!(answer(&told, &device), None);
        assert_eq!(device.lock().next_report(), Some(vec![3, 4]));
    }

    #[test]
    fn what_it_says_of_itself_is_where_the_kernel_looks() {
        let about = About {
            vendor: 0x054c,
            product: 0x0ce6,
            version: 0x0100,
            name: "Pad".into(),
            address: "02:00:00:00:00:01".into(),
            descriptor: vec![5, 1],
        };
        let event = about.create();
        assert_eq!(event.len(), 280 + 2);
        assert_eq!(event[4..8], *b"Pad\0");
        assert_eq!(event[196..198], *b"02");
        assert_eq!(event[260..268], [2, 0, 5, 0, 0x4c, 0x05, 0, 0]);
    }
}
