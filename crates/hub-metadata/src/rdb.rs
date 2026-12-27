//! Reading RetroArch's `.rdb` game databases.
//!
//! A database is a header followed by one MessagePack map per release, ending
//! with a nil. Only what those files use of MessagePack is understood. They come
//! from the network, so every length is checked against the data.

/// `RARCHDB\0` and the offset of a trailing index that is not needed here.
const HEADER_LEN: usize = 16;

/// One release of a game.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Release {
    /// Its name, by No-Intro or Redump convention.
    pub name: String,
    /// The file the name was given to.
    pub rom_name: String,
    pub genre: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    pub year: Option<u32>,
    pub players: Option<u32>,
}

/// The releases in a database, or `None` if it is not one. Reading stops at the
/// first malformed record, keeping those before it.
pub fn releases(data: &[u8]) -> Option<Vec<Release>> {
    let mut rest = data
        .strip_prefix(b"RARCHDB\0")
        .and_then(|_| data.get(HEADER_LEN..))?;
    let mut releases = Vec::new();
    while let Some(release) = release(&mut rest) {
        releases.push(release);
    }
    Some(releases)
}

enum Value<'a> {
    Text(&'a [u8]),
    Number(u64),
    Other,
}

fn release(data: &mut &[u8]) -> Option<Release> {
    let length = match take(data, 1)?[0] {
        tag @ 0x80..=0x8f => usize::from(tag & 0x0f),
        0xde => number(data, 2)?.try_into().ok()?,
        0xdf => number(data, 4)?.try_into().ok()?,
        _ => return None,
    };
    let mut release = Release::default();
    for _ in 0..length {
        let Value::Text(key) = value(data)? else {
            return None;
        };
        let text = |bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes).trim().to_string();
            (!text.is_empty()).then_some(text)
        };
        match (key, value(data)?) {
            (b"name", Value::Text(name)) => release.name = text(name).unwrap_or_default(),
            (b"rom_name", Value::Text(name)) => release.rom_name = text(name).unwrap_or_default(),
            (b"genre", Value::Text(genre)) => release.genre = text(genre),
            (b"developer", Value::Text(developer)) => release.developer = text(developer),
            (b"publisher", Value::Text(publisher)) => release.publisher = text(publisher),
            (b"description", Value::Text(about)) => release.description = text(about),
            (b"releaseyear", Value::Number(year)) => release.year = year.try_into().ok(),
            (b"users", Value::Number(players)) => release.players = players.try_into().ok(),
            _ => {}
        }
    }
    Some(release)
}

fn value<'a>(data: &mut &'a [u8]) -> Option<Value<'a>> {
    let text =
        |data: &mut &'a [u8], length: u64| take(data, length.try_into().ok()?).map(Value::Text);
    match take(data, 1)?[0] {
        tag @ 0x00..=0x7f => Some(Value::Number(tag.into())),
        tag @ 0xa0..=0xbf => text(data, (tag & 0x1f).into()),
        0xc0 | 0xc2 | 0xc3 => Some(Value::Other),
        tag @ (0xc4..=0xc6 | 0xd9..=0xdb) => {
            let width = if tag < 0xd0 { tag - 0xc4 } else { tag - 0xd9 };
            let length = number(data, 1 << width)?;
            text(data, length)
        }
        tag @ 0xcc..=0xcf => number(data, 1 << (tag - 0xcc)).map(Value::Number),
        // Signed: no field read here is ever negative.
        tag @ 0xd0..=0xd3 => take(data, 1 << (tag - 0xd0)).map(|_| Value::Other),
        _ => None,
    }
}

/// A big-endian number of `width` bytes.
fn number(data: &mut &[u8], width: usize) -> Option<u64> {
    let bytes = take(data, width)?;
    Some(bytes.iter().fold(0, |n, byte| n << 8 | u64::from(*byte)))
}

fn take<'a>(data: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (taken, rest) = data.split_at_checked(length)?;
    *data = rest;
    Some(taken)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Builds a database of records with text and number fields.
    pub fn database(records: &[&[(&str, Result<&str, u16>)]]) -> Vec<u8> {
        let mut data = b"RARCHDB\0\0\0\0\0\0\0\0\0".to_vec();
        let text = |data: &mut Vec<u8>, text: &str| {
            data.extend([0xd9, u8::try_from(text.len()).unwrap()]);
            data.extend(text.as_bytes());
        };
        for record in records {
            data.push(0x80 | u8::try_from(record.len()).unwrap());
            for (key, value) in *record {
                text(&mut data, key);
                match value {
                    Ok(value) => text(&mut data, value),
                    Err(number) => {
                        data.push(0xcd);
                        data.extend(number.to_be_bytes());
                    }
                }
            }
        }
        data.push(0xc0);
        data
    }

    #[test]
    fn releases_are_read() {
        let data = database(&[
            &[
                ("name", Ok("A (USA)")),
                ("genre", Ok("RPG")),
                ("releaseyear", Err(1995)),
                ("crc", Ok("xx")),
            ],
            &[("name", Ok("B")), ("users", Err(2))],
        ]);
        let found = releases(&data).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "A (USA)");
        assert_eq!(found[0].genre.as_deref(), Some("RPG"));
        assert_eq!(found[0].year, Some(1995));
        assert_eq!(found[1].players, Some(2));
    }

    #[test]
    fn damaged_data_is_survived() {
        assert_eq!(releases(b"<html>"), None);
        assert_eq!(releases(b"RARCHDB\0"), None);
        let data = database(&[&[("name", Ok("A"))], &[("name", Ok("B"))]]);
        for length in 16..data.len() {
            assert!(releases(&data[..length]).unwrap().len() <= 2);
        }
        // A length far beyond the data.
        let mut data = b"RARCHDB\0\0\0\0\0\0\0\0\0".to_vec();
        data.extend([0x81, 0xdb, 0xff, 0xff, 0xff, 0xff]);
        assert_eq!(releases(&data), Some(Vec::new()));
    }
}
