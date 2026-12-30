//! A USB port that is not there, with a gamepad in it: the kernel's `vhci-hcd`, which is made for devices
//! that another computer has (USB/IP). To its drivers the gamepad is as any other. Only for root.

use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::device::Shared;

const PORTS: &str = "/sys/devices/platform/vhci_hcd.0";

/// Where gamepads report, and where they are told something.
const IN: u8 = 0x81;
const OUT: u8 = 0x02;
/// The most in one packet of a device of full speed.
const PACKET: u16 = 64;

/// "Broken pipe" and "connection reset", by which a request is turned down or called off.
const STALL: i32 = -32;
const CALLED_OFF: i32 = -104;

/// What stands in the descriptors of a device.
pub struct About {
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
    /// Class, subclass and protocol.
    pub class: [u8; 3],
    pub maker: String,
    pub name: String,
    pub serial: String,
    pub interface: Interface,
}

/// What the gamepad is spoken to by.
pub enum Interface {
    /// As a HID device with this report descriptor.
    Hid(Vec<u8>),
    /// As its maker likes, with this class, subclass and protocol.
    Own([u8; 3]),
}

/// A gamepad that is plugged in until this is dropped.
pub struct Usb {
    line: UnixStream,
}

impl Usb {
    pub fn plug(about: About, device: Shared) -> io::Result<Self> {
        let (kernel, line) = UnixStream::pair()?;
        let port = free_port()?;
        let served = Arc::new(Line {
            answers: Mutex::new(line.try_clone()?),
            waiting: Mutex::default(),
            open: AtomicBool::new(true),
            about,
            device,
        });
        let requests = line.try_clone()?;
        let server = Arc::clone(&served);
        // Both end when the line is closed.
        thread::spawn(move || server.serve(requests));
        thread::spawn(move || {
            while served.open.load(Ordering::Relaxed) && served.report().is_ok() {
                thread::sleep(served.device.pace());
            }
        });
        // Port, socket, any number for the device, and full speed.
        let fd = kernel.as_raw_fd();
        fs::write(
            format!("{PORTS}/attach"),
            format!("{port} {fd} {} 2", 0x1_0000 + port + 1),
        )?;
        Ok(Self { line })
    }
}

impl Drop for Usb {
    fn drop(&mut self) {
        // The kernel takes that for the cable being pulled out.
        let _ = self.line.shutdown(Shutdown::Both);
    }
}

fn free_port() -> io::Result<u32> {
    let ports = fs::read_to_string(format!("{PORTS}/status"))?;
    let free = ports.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let slow = words.next()? == "hs";
        let port = words.next()?.parse().ok()?;
        (slow && words.next()? == "004").then_some(port)
    });
    free.ok_or_else(|| io::Error::other("all pretended USB ports are in use"))
}

struct Line {
    answers: Mutex<UnixStream>,
    /// Requests for a report that were not answered yet.
    waiting: Mutex<Vec<u32>>,
    open: AtomicBool,
    about: About,
    device: Shared,
}

impl Line {
    /// Does what the kernel asks for, until the line is closed.
    fn serve(&self, mut requests: UnixStream) {
        while self.answer_next(&mut requests).is_ok() {}
        self.open.store(false, Ordering::Relaxed);
    }

    fn answer_next(&self, requests: &mut UnixStream) -> io::Result<()> {
        let mut head = [0; 48];
        requests.read_exact(&mut head)?;
        let number =
            |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (command, id, reads, endpoint) = (number(0), number(4), number(12) == 1, number(16));
        if command == 2 {
            return self.call_off(id, number(20));
        }
        let size = usize::try_from(number(24)).unwrap_or(0);
        let mut data = vec![0; if reads { 0 } else { size }];
        requests.read_exact(&mut data)?;
        match (endpoint, reads) {
            (0, _) => {
                let mut setup = [0; 8];
                setup.copy_from_slice(&head[40..]);
                match self.control(setup, &data) {
                    Some(mut answer) if reads => {
                        answer.truncate(size);
                        self.answer(id, 0, &answer, answer.len())
                    }
                    Some(_) => self.answer(id, 0, &[], size),
                    None => self.answer(id, STALL, &[], 0),
                }
            }
            (_, true) => {
                self.waiting().push(id);
                Ok(())
            }
            (_, false) => {
                self.device.lock().told(&data);
                self.answer(id, 0, &[], size)
            }
        }
    }

    /// Answers a request to the device as such, or nothing if it does not know it.
    fn control(&self, setup: [u8; 8], data: &[u8]) -> Option<Vec<u8>> {
        let [kind, request, low, high, ..] = setup;
        match (kind, request) {
            // The status, and descriptors.
            (0x80..=0x82, 0) => Some(vec![0, 0]),
            (0x80, 6) => match high {
                1 => Some(self.about.device()),
                2 => Some(self.about.configuration()),
                3 => self.about.string(low),
                _ => None,
            },
            (0x81, 6) if high == 0x22 => match &self.about.interface {
                Interface::Hid(descriptor) => Some(descriptor.clone()),
                Interface::Own(_) => None,
            },
            // A report that is asked for: a feature, or what is held now.
            (0xa1, 1) if high == 3 => self.device.lock().model.feature(low),
            (0xa1, 1) if high == 1 => Some(self.device.lock().state()),
            // One that is written.
            (0x21, 9) => {
                self.device.lock().told(data);
                Some(Vec::new())
            }
            (0..0x80, _) => Some(Vec::new()),
            _ => None,
        }
    }

    /// Reports what there is to say to those who wait for it.
    fn report(&self) -> io::Result<()> {
        loop {
            let Some(id) = self.waiting().first().copied() else {
                return Ok(());
            };
            let Some(report) = self.device.lock().next_report() else {
                return Ok(());
            };
            // It may have been called off by now, which the kernel then puts up with.
            self.waiting().retain(|waiting| *waiting != id);
            self.answer(id, 0, &report, report.len())?;
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Vec<u32>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn call_off(&self, id: u32, called_off: u32) -> io::Result<()> {
        let mut waiting = self.waiting();
        let before = waiting.len();
        waiting.retain(|waiting| *waiting != called_off);
        let status = if waiting.len() < before {
            CALLED_OFF
        } else {
            0
        };
        drop(waiting);
        self.send(4, id, status, 0, &[])
    }

    fn answer(&self, id: u32, status: i32, data: &[u8], done: usize) -> io::Result<()> {
        self.send(3, id, status, u32::try_from(done).unwrap_or(0), data)
    }

    fn send(&self, command: u32, id: u32, status: i32, done: u32, data: &[u8]) -> io::Result<()> {
        let mut message = Vec::with_capacity(48 + data.len());
        for number in [command, id, 0, 0, 0, status.cast_unsigned(), done] {
            message.extend(number.to_be_bytes());
        }
        message.resize(48, 0);
        message.extend(data);
        let mut line = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        line.write_all(&message)
    }
}

impl About {
    fn device(&self) -> Vec<u8> {
        let mut bytes = vec![18, 1, 0x00, 0x02];
        bytes.extend(self.class);
        bytes.push(8);
        for number in [self.vendor, self.product, self.version] {
            bytes.extend(number.to_le_bytes());
        }
        // Which texts say who made it, its name and its own number.
        bytes.extend([u8::from(!self.maker.is_empty()), 2, 3, 1]);
        bytes
    }

    /// One configuration with one interface, that has one endpoint each way.
    fn configuration(&self) -> Vec<u8> {
        let class = match self.interface {
            Interface::Hid(_) => [3, 0, 0],
            Interface::Own(class) => class,
        };
        let mut interface = vec![9, 4, 0, 0, 2];
        interface.extend(class);
        interface.push(0);
        if let Interface::Hid(descriptor) = &self.interface {
            interface.extend([9, 0x21]);
            // As in the device, and it is this one that becomes the version of the gamepad.
            interface.extend(self.version.to_le_bytes());
            interface.extend([0, 1, 0x22]);
            interface.extend(u16::try_from(descriptor.len()).unwrap_or(0).to_le_bytes());
        }
        for endpoint in [IN, OUT] {
            interface.extend([7, 5, endpoint, 3]);
            interface.extend(PACKET.to_le_bytes());
            interface.push(4);
        }
        let mut bytes = vec![9, 2];
        bytes.extend(
            u16::try_from(9 + interface.len())
                .unwrap_or(0)
                .to_le_bytes(),
        );
        bytes.extend([1, 1, 0, 0xa0, 250]);
        bytes.extend(interface);
        bytes
    }

    fn string(&self, index: u8) -> Option<Vec<u8>> {
        let text = match index {
            // That it speaks English.
            0 => return Some(vec![4, 3, 9, 4]),
            1 if self.maker.is_empty() => return None,
            1 => &self.maker,
            2 => &self.name,
            3 => &self.serial,
            _ => return None,
        };
        let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut bytes = vec![u8::try_from(2 + units.len()).ok()?, 3];
        bytes.extend(units);
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_descriptors_have_the_lengths_they_say() {
        let about = About {
            vendor: 0x045e,
            product: 0x028e,
            version: 0x0114,
            class: [0xff; 3],
            maker: String::new(),
            name: "Pad".into(),
            serial: "1".into(),
            interface: Interface::Hid(vec![0; 300]),
        };
        assert_eq!(about.device().len(), 18);
        assert_eq!(about.device()[8..12], [0x5e, 0x04, 0x8e, 0x02]);
        let configuration = about.configuration();
        assert_eq!(usize::from(configuration[2]), configuration.len());
        // After the header and the interface, that the report descriptor has 300 bytes.
        assert_eq!(configuration[18..27], [9, 0x21, 0x14, 1, 0, 1, 0x22, 44, 1]);
        assert_eq!(about.string(2), Some(vec![8, 3, b'P', 0, b'a', 0, b'd', 0]));
        assert_eq!(about.string(9), None);
    }
}
