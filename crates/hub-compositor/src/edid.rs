//! What a display says of itself: the first block of its EDID, by the standard E-EDID A.2 of VESA.

/// How every one begins.
const BEGIN: [u8; 8] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];
const LENGTH: usize = 128;
/// Where the descriptors are, and how long each is.
const DESCRIPTORS: std::ops::Range<usize> = 54..126;
const DESCRIPTOR: usize = 18;
/// What a descriptor is about, if it has a text.
const NAME: u8 = 0xFC;
const SERIAL: u8 = 0xFF;

/// Who a display is.
#[derive(PartialEq, Eq, Debug)]
pub struct Identity {
    /// Its maker, its model and its serial number.
    pub id: String,
    /// Whether it says the last of these. Others of the same model are the same without that.
    pub has_serial: bool,
    /// What it is called, if it says that.
    pub name: Option<String>,
}

/// Reads what is in `edid`, if it is one.
pub fn read(edid: &[u8]) -> Option<Identity> {
    let block = edid.get(..LENGTH)?;
    let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
    if !block.starts_with(&BEGIN) || sum != 0 {
        return None;
    }
    let maker = u16::from_be_bytes([block[8], block[9]]);
    // Three letters of five bits each, of which A is 1.
    let letter = |shift: u16| char::from(b'@' + ((maker >> shift) & 0b1_1111) as u8);
    let maker: String = [10, 5, 0].map(letter).iter().collect();
    let model = u16::from_le_bytes([block[10], block[11]]);
    let number = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);

    let text = |about: u8| {
        let (descriptors, _) = block[DESCRIPTORS].as_chunks::<DESCRIPTOR>();
        let mut descriptors = descriptors.iter();
        let found = descriptors.find(|it| it[..3] == [0, 0, 0] && it[3] == about)?;
        let text = found[5..].split(|byte| *byte == b'\n').next()?;
        let text: String = text
            .iter()
            .map(|byte| char::from(*byte))
            .filter(|letter| letter.is_ascii_graphic() || *letter == ' ')
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let serial = text(SERIAL).or_else(|| (number != 0).then(|| number.to_string()));
    let mut id = format!("{maker}-{model:04X}");
    let has_serial = serial.is_some();
    if let Some(serial) = serial {
        id = format!("{id}-{serial}");
    }
    Some(Identity {
        id,
        has_serial,
        name: text(NAME),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One by "DEL", of the model A0B1.
    fn edid(number: u32, texts: &[(u8, &str)]) -> Vec<u8> {
        let mut block = vec![0; LENGTH];
        block[..8].copy_from_slice(&BEGIN);
        block[8..10].copy_from_slice(&0b0_00100_00101_01100_u16.to_be_bytes());
        block[10..12].copy_from_slice(&0xA0B1_u16.to_le_bytes());
        block[12..16].copy_from_slice(&number.to_le_bytes());
        for (at, (about, text)) in texts.iter().enumerate() {
            // The first one is a mode.
            let at = DESCRIPTORS.start + (at + 1) * DESCRIPTOR;
            block[at + 3] = *about;
            let text = format!("{text}\n{:12}", "");
            block[at + 5..at + DESCRIPTOR].copy_from_slice(&text.as_bytes()[..13]);
        }
        let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        block[LENGTH - 1] = sum.wrapping_neg();
        block
    }

    #[test]
    fn a_display_says_who_it_is() {
        let full = edid(7, &[(NAME, "DELL U2720Q"), (SERIAL, "8XK3J")]);
        let identity = Identity {
            id: "DEL-A0B1-8XK3J".into(),
            has_serial: true,
            name: Some("DELL U2720Q".into()),
        };
        assert_eq!(read(&full), Some(identity));
        // A block about more comes after it.
        assert_eq!(read(&[full.clone(), vec![0; 128]].concat()), read(&full));
    }

    #[test]
    fn what_it_does_not_say_is_left_out() {
        let id = |edid: &[u8]| read(edid).map(|it| (it.id, it.has_serial, it.name));
        let known = Some(("DEL-A0B1-7".into(), true, None));
        assert_eq!(id(&edid(7, &[])), known);
        assert_eq!(
            id(&edid(0, &[(NAME, "  ")])),
            Some(("DEL-A0B1".into(), false, None))
        );
    }

    #[test]
    fn what_is_broken_is_none() {
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[0; 128]), None);
        let mut broken = edid(7, &[]);
        broken[12] = 8;
        assert_eq!(read(&broken), None);
        assert_eq!(read(&broken[..100]), None);
    }
}
