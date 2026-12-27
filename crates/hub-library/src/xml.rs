//! A small reader for the flat XML records community metadata files use.
//!
//! `gamelist.xml`, Kodi `.nfo` and `ComicInfo.xml` all have the same shape: an
//! element whose direct children are named text values. Real files are often
//! not quite well-formed XML documents — several root elements, or a bare URL
//! after the last one — so this keeps every record read before an error rather
//! than rejecting the file.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::escape::unescape;
use quick_xml::events::Event;

/// The child elements of a record that hold text, by lower-cased name, and its own
/// attributes, by name with an `@` before it. The first of several children with one
/// name wins.
pub type Record = HashMap<String, String>;

/// Every element in `xml` with one of the `names`, wherever it is, paired with
/// its (lower-cased) name. Name matching ignores case.
pub fn records(xml: &[u8], names: &[&str]) -> Vec<(String, Record)> {
    let text = String::from_utf8_lossy(xml);
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut found = Vec::new();
    // The record being read, and the field within it, each with the depth of
    // its element.
    let mut record: Option<(usize, String, Record)> = None;
    let mut field: Option<(usize, String, String)> = None;
    let mut depth = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                depth += 1;
                let name = String::from_utf8_lossy(tag.name().as_ref()).to_ascii_lowercase();
                match &record {
                    None if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) => {
                        let attributes = tag.attributes().flatten().map(|attribute| {
                            let name = String::from_utf8_lossy(attribute.key.as_ref());
                            let value = String::from_utf8_lossy(&attribute.value);
                            (
                                format!("@{}", name.to_ascii_lowercase()),
                                value.into_owned(),
                            )
                        });
                        record = Some((depth, name, attributes.collect()));
                    }
                    Some((parent, ..)) if depth == parent + 1 => {
                        field = Some((depth, name, String::new()));
                    }
                    _ => {}
                }
            }
            Ok(Event::End(_)) => {
                if let Some((_, name, value)) = field.take_if(|(at, ..)| *at == depth)
                    && let Some((_, _, record)) = &mut record
                    && !value.trim().is_empty()
                {
                    record.entry(name).or_insert_with(|| value.trim().into());
                }
                if let Some((_, name, record)) = record.take_if(|(at, ..)| *at == depth) {
                    found.push((name, record));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Text(text)) => {
                if let (Some((_, _, value)), Ok(text)) = (&mut field, text.decode()) {
                    value.push_str(&text);
                }
            }
            Ok(Event::CData(data)) => {
                if let (Some((_, _, value)), Ok(text)) = (&mut field, data.decode()) {
                    value.push_str(&text);
                }
            }
            // `&amp;` and friends arrive as events of their own. An entity we
            // cannot resolve is dropped; nothing external is ever loaded.
            Ok(Event::GeneralRef(entity)) => {
                if let (Some((_, _, value)), Ok(name)) = (&mut field, entity.decode())
                    && let Ok(text) = unescape(&format!("&{name};"))
                {
                    value.push_str(&text);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => {
                tracing::debug!(%error, records = found.len(), "stopped at malformed XML");
                break;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_direct_children_and_entities() {
        let xml = "\u{feff}<?xml version=\"1.0\"?>
            <list><Game id=\"1\"><Name> Tom &amp; Jerry &#33;</Name><name>second</name>
            <nested><path>inner</path></nested><empty/><path><![CDATA[a<b]]></path></Game>
            <game><name>B</name></game></list>";
        let records = records(xml.as_bytes(), &["game"]);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].1["name"], "Tom & Jerry !");
        assert_eq!(records[0].1["path"], "a<b");
        assert_eq!(records[0].1["@id"], "1");
        assert_eq!(records[1].1["name"], "B");
    }

    #[test]
    fn keeps_what_precedes_an_error() {
        let nfo = b"<movie><title>Akira</title></movie>\nhttps://example.org/?a=1&b=2";
        assert_eq!(records(nfo, &["movie"])[0].1["title"], "Akira");

        let truncated = b"<l><game><name>A</name></game><game><name>B</na";
        assert_eq!(records(truncated, &["game"]).len(), 1);
        assert!(records(b"\xff\xfe\x00not xml", &["game"]).is_empty());
    }
}
