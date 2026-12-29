use crate::input::{InputStyle, KeyLayout, KeyboardStyle, LayoutChoice, MouseStyle};

use super::*;

fn layout(layout: &str, variant: &str) -> KeyLayout {
    KeyLayout {
        layout: layout.into(),
        variant: variant.into(),
    }
}

fn with(keyboard: KeyboardStyle, mouse: Option<MouseStyle>) -> Preferences {
    let choice = |of: KeyLayout, name: &str| LayoutChoice {
        layout: of,
        name: name.into(),
    };
    let layouts = [
        choice(layout("us", ""), "English (US)"),
        choice(layout("us", "intl"), "English (US, intl.)"),
        choice(layout("vn", ""), "Vietnamese"),
    ];
    Preferences {
        input: InputStyle {
            keyboard: Some(keyboard),
            layouts: layouts.into(),
            mouse,
            ..InputStyle::default()
        },
        ..preferences()
    }
}

fn rows(pages: &SettingsPages) -> Vec<(String, String)> {
    let rows = pages.view().rows.into_iter();
    rows.map(|row| (row.label, row.value)).collect()
}

#[test]
fn only_what_is_up_to_hub_is_there() {
    let mut pages = pages(with(KeyboardStyle::default(), None));
    pages.pick_section(2);
    let system = ("Keyboard".into(), "Same as the system".into());
    assert_eq!(rows(&pages), [system]);
    pages.pick_row(0);
    // The desktop has them again.
    pages.set_preferences(preferences());
    assert_eq!(pages.view().page, "Input");
    assert!(rows(&pages).is_empty());
}

#[test]
fn a_layout_is_chosen_by_its_language() {
    let mut pages = pages(with(KeyboardStyle::default(), None));
    open(&mut pages, &["Input", "Keyboard", "Layout"]);
    let labels = rows(&pages).into_iter().map(|(label, _)| label);
    let labels: Vec<_> = labels.collect();
    assert_eq!(labels, ["Same as the system", "English (US)", "Vietnamese"]);
    let only = press(&mut pages, &[Down, Down, Confirm]);
    let style = |layout| KeyboardStyle {
        layout: Some(layout),
        ..KeyboardStyle::default()
    };
    let vietnamese = SettingsRequest::Keyboard(style(layout("vn", "")));
    assert_eq!(only, Some(vietnamese));

    let intl = style(layout("us", "intl"));
    open(&mut pages, &["Input", "Keyboard", "Layout"]);
    let second = press(&mut pages, &[Down, Confirm, Down, Confirm]);
    assert_eq!(second, Some(SettingsRequest::Keyboard(intl.clone())));

    pages.set_preferences(with(intl, None));
    open(&mut pages, &["Input", "Keyboard"]);
    assert_eq!(rows(&pages)[0].1, "English (US, intl.)");
    press(&mut pages, &[Confirm]);
    assert_eq!(pages.view().focused, 1);
    press(&mut pages, &[Confirm]);
    let shown = pages.view();
    assert_eq!(
        (shown.focused, &shown.rows[1].control),
        (1, &ViewControl::Chosen)
    );
}

#[test]
fn keys_repeat_as_is_chosen() {
    let mut pages = pages(with(KeyboardStyle::default(), None));
    open(&mut pages, &["Input", "Keyboard"]);
    let values: Vec<_> = rows(&pages).into_iter().map(|(_, value)| value).collect();
    assert_eq!(values, ["Same as the system", "500 ms", "30 per second"]);
    let sooner = press(&mut pages, &[Down, Confirm, Up, Confirm]);
    let sooner = sooner.expect("something is asked for");
    let style = KeyboardStyle {
        delay: 400,
        ..KeyboardStyle::default()
    };
    assert_eq!(sooner, SettingsRequest::Keyboard(style));
}

#[test]
fn the_mouse_stops_at_its_fastest() {
    let style = MouseStyle {
        speed: 5,
        ..MouseStyle::default()
    };
    let mut pages = pages(with(KeyboardStyle::default(), Some(style)));
    open(&mut pages, &["Input", "Mouse"]);
    let asked = SettingsRequest::Mouse;
    assert_eq!(press(&mut pages, &[Right]), Some(asked(style)));
    let slower = MouseStyle { speed: 4, ..style };
    assert_eq!(press(&mut pages, &[Left]), Some(asked(slower)));
    let slowest = MouseStyle { speed: -5, ..style };
    assert_eq!(press(&mut pages, &[Confirm]), Some(asked(slowest)));
    let turned = MouseStyle {
        natural: true,
        ..style
    };
    let natural = press(&mut pages, &[Down, Down, Down, Confirm]);
    assert_eq!(natural, Some(asked(turned)));
}
