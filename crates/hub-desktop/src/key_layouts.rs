//! The layouts that keyboards can have, as the system lists them (ADR-0093).

use hub_core::{KeyLayout, LayoutChoice};
use quick_xml::Reader;
use quick_xml::events::Event;

/// Where the system has all of them, with their names in English.
const LIST: &str = "/usr/share/X11/xkb/rules/evdev.xml";
/// The one of the user's own making, which has no name.
const CUSTOM: &str = "custom";
/// The one that every system has.
const USUAL: &str = "us";

/// All there are, by name. The variants of one follow it.
pub fn all() -> Vec<LayoutChoice> {
    match std::fs::read_to_string(LIST) {
        Ok(list) => read(&list),
        Err(error) => {
            tracing::warn!(%error, "nobody knows which layouts there are");
            Vec::new()
        }
    }
}

/// Those in a `list` of the X keyboard extension.
fn read(list: &str) -> Vec<LayoutChoice> {
    let mut reader = Reader::from_str(list);
    let mut inside: Vec<String> = Vec::new();
    // Each with its variants after it.
    let mut found: Vec<Vec<LayoutChoice>> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
                let one = |layout: String| LayoutChoice {
                    layout: KeyLayout {
                        layout,
                        variant: String::new(),
                    },
                    name: String::new(),
                };
                match (&*name, found.last_mut()) {
                    ("layout", _) => found.push(vec![one(String::new())]),
                    ("variant", Some(all)) => {
                        let layout = all[0].layout.layout.clone();
                        all.push(one(layout));
                    }
                    _ => {}
                }
                inside.push(name);
            }
            Ok(Event::End(_)) => drop(inside.pop()),
            Ok(Event::Text(text)) => {
                let Ok(text) = text.decode() else { continue };
                let text = text.trim();
                let last = found.last_mut().and_then(|all| all.last_mut());
                let place: Vec<_> = inside.iter().rev().take(3).map(|one| &**one).collect();
                match (&*place, last) {
                    (["name", "configItem", "layout"], Some(one)) => {
                        one.layout.layout.push_str(text);
                    }
                    (["name", "configItem", "variant"], Some(one)) => {
                        one.layout.variant.push_str(text);
                    }
                    (["description", "configItem", "layout" | "variant"], Some(one)) => {
                        one.name.push_str(text);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, "the list of layouts is broken");
                break;
            }
        }
    }
    found.retain(|all| all[0].layout.layout != CUSTOM);
    found.sort_by(|one, other| one[0].name.cmp(&other[0].name));
    found.into_iter().flatten().collect()
}

/// The one that the system is set to. It takes its time.
#[cfg(target_os = "linux")]
pub fn of_system() -> KeyLayout {
    let ask = || -> zbus::Result<KeyLayout> {
        let system = zbus::blocking::Connection::system()?;
        let locale = "org.freedesktop.locale1";
        let proxy =
            zbus::blocking::Proxy::new(&system, locale, "/org/freedesktop/locale1", locale)?;
        let layouts: String = proxy.get_property("X11Layout")?;
        let variants: String = proxy.get_property("X11Variant")?;
        Ok(first(&layouts, &variants))
    };
    ask().unwrap_or_else(|error| {
        tracing::info!(%error, "the system does not say which layout it has");
        first("", "")
    })
}

#[cfg(not(target_os = "linux"))]
pub fn of_system() -> KeyLayout {
    first("", "")
}

/// The first of several, which is the one that counts until somebody changes that.
fn first(layouts: &str, variants: &str) -> KeyLayout {
    let first = |all: &str| all.split(',').next().unwrap_or_default().trim().to_string();
    let layout = first(layouts);
    if layout.is_empty() {
        return KeyLayout {
            layout: USUAL.into(),
            variant: String::new(),
        };
    }
    KeyLayout {
        layout,
        variant: first(variants),
    }
}

/// How `layout` is written on the command line: `de`, or `de+nodeadkeys`.
pub fn text(layout: &KeyLayout) -> String {
    match &*layout.variant {
        "" => layout.layout.clone(),
        variant => format!("{}+{variant}", layout.layout),
    }
}

/// The one that is written so.
pub fn from_text(text: &str) -> KeyLayout {
    let (layout, variant) = text.split_once('+').unwrap_or((text, ""));
    KeyLayout {
        layout: layout.into(),
        variant: variant.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOME: &str = r#"<?xml version="1.0"?><!DOCTYPE xkbConfigRegistry SYSTEM "xkb.dtd">
        <xkbConfigRegistry><modelList><model><configItem><name>pc105</name>
        <description>PC</description></configItem></model></modelList>
        <layoutList>
        <layout><configItem><name>us</name><!-- a --><shortDescription>en</shortDescription>
          <description>English (US)</description></configItem><variantList>
          <variant><configItem><name>intl</name><description>English (intl.)</description>
          </configItem></variant></variantList></layout>
        <layout><configItem><name>custom</name><description>Own</description></configItem></layout>
        <layout><configItem><name>al</name><description>Albanian</description></configItem>
          <variantList/></layout>
        </layoutList>
        <optionList><group><configItem><name>grp</name><description>Switching</description>
        </configItem></group></optionList></xkbConfigRegistry>"#;

    #[test]
    fn layouts_are_listed_by_name_with_their_variants() {
        let all = read(SOME);
        let all: Vec<_> = all
            .iter()
            .map(|one| (text(&one.layout), &*one.name))
            .collect();
        let expected = [
            ("al", "Albanian"),
            ("us", "English (US)"),
            ("us+intl", "English (intl.)"),
        ];
        assert_eq!(all, expected.map(|(layout, name)| (layout.into(), name)));
    }

    #[test]
    fn what_is_written_is_read_again() {
        for layout in ["de", "de+nodeadkeys"] {
            assert_eq!(text(&from_text(layout)), layout);
        }
    }

    #[test]
    fn the_first_layout_of_the_system_counts() {
        assert_eq!(text(&first("", "")), "us");
        assert_eq!(text(&first("de,us", "nodeadkeys,")), "de+nodeadkeys");
        assert_eq!(text(&first("fr", "")), "fr");
    }
}
