//! What the user has in their hands: the keyboard, the mouse, and the way to the gamepads.

use crate::input::{
    DELAYS, KeyLayout, KeyboardStyle, LayoutChoice, MouseStyle, RATES, SCROLLS, SPEEDS,
};

use super::{Action, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl};

impl SettingsPages {
    /// What there is of it that can be set up here.
    pub(super) fn input(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let input = &self.preferences.input;
        let keyboard = input.keyboard.as_ref().map(|keyboard| {
            Row::new(texts.keyboard, Action::Open(Page::Keyboard))
                .value(self.layout_name(keyboard.layout.as_ref()))
        });
        let mouse = input.mouse;
        let mouse = mouse.map(|_| Row::new(texts.mouse, Action::Open(Page::Mouse)));
        let gamepads = &self.preferences.gamepads;
        let gamepads = (!gamepads.is_empty()).then(|| {
            Row::new(texts.gamepads, Action::Open(Page::Gamepads)).value(gamepads.len().to_string())
        });
        [keyboard, mouse, gamepads].into_iter().flatten().collect()
    }

    pub(super) fn keyboard_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let Some(style) = &self.preferences.input.keyboard else {
            return Vec::new();
        };
        let layout = Row::new(texts.key_layout, Action::Open(Page::KeyLayouts))
            .value(self.layout_name(style.layout.as_ref()));
        let with = |change: fn(&mut KeyboardStyle, u32), value| {
            let mut style = style.clone();
            change(&mut style, value);
            SettingsRequest::Keyboard(style)
        };
        let delay = self.choice(
            texts.key_delay,
            &DELAYS,
            style.delay,
            |delay| format!("{delay} ms"),
            |delay| with(|style, delay| style.delay = delay, delay),
        );
        let rate = self.choice(
            texts.key_rate,
            &RATES,
            style.rate,
            texts.per_second,
            |rate| with(|style, rate| style.rate = rate, rate),
        );
        vec![layout, delay, rate]
    }

    /// The usual layouts, after what the system says. One with others opens those.
    pub(super) fn layout_rows(&self) -> Vec<Row> {
        let chosen = self.chosen_layout();
        let system = self
            .layout_row(self.texts().settings.system_layout, None)
            .chosen(chosen.is_none());
        let layouts = &self.preferences.input.layouts;
        let usual = layouts.iter().filter(|one| one.layout.variant.is_empty());
        let rows = usual.map(|usual| {
            let name = &usual.layout.layout;
            let is_it = chosen.is_some_and(|chosen| chosen.layout == *name);
            if self.variants(name).nth(1).is_none() {
                return self
                    .layout_row(&usual.name, Some(&usual.layout))
                    .chosen(is_it);
            }
            let used = is_it.then(|| self.layout_name(chosen));
            Row::new(
                usual.name.as_str(),
                Action::Open(Page::Variants(name.clone())),
            )
            .value(used.unwrap_or_default())
        });
        std::iter::once(system).chain(rows).collect()
    }

    /// Which row of the page for all layouts is the one in use, or the first.
    pub(super) fn layout_in_use(&self) -> usize {
        let Some(chosen) = self.chosen_layout() else {
            return 0;
        };
        let layouts = self.preferences.input.layouts.iter();
        let mut usual = layouts.filter(|one| one.layout.variant.is_empty());
        let at = usual.position(|one| one.layout.layout == chosen.layout);
        at.map_or(0, |at| at + 1)
    }

    /// All there are for the `layout` of a language.
    pub(super) fn variant_rows(&self, layout: &str) -> Vec<Row> {
        let chosen = self.chosen_layout();
        let rows = self.variants(layout).map(|one| {
            self.layout_row(&one.name, Some(&one.layout))
                .chosen(chosen == Some(&one.layout))
        });
        rows.collect()
    }

    /// Which row of the page for `layout` is the one in use, or the first.
    pub(super) fn variant_in(&self, layout: &str) -> usize {
        let chosen = self.chosen_layout();
        let at = self
            .variants(layout)
            .position(|one| chosen == Some(&one.layout));
        at.unwrap_or(0)
    }

    pub(super) fn mouse_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let Some(style) = self.preferences.input.mouse else {
            return Vec::new();
        };
        let switch = |label, on, other| {
            Row::new(label, Action::Request(SettingsRequest::Mouse(other)))
                .control(ViewControl::Switch(on))
        };
        let accelerates = !style.accelerates;
        let natural = !style.natural;
        let left_handed = !style.left_handed;
        vec![
            level(0, texts.mouse_speed, &SPEEDS, style.speed, |speed| {
                SettingsRequest::Mouse(MouseStyle { speed, ..style })
            }),
            switch(
                texts.mouse_acceleration,
                style.accelerates,
                MouseStyle {
                    accelerates,
                    ..style
                },
            ),
            level(2, texts.scroll_speed, &SCROLLS, style.scroll, |scroll| {
                SettingsRequest::Mouse(MouseStyle { scroll, ..style })
            }),
            switch(
                texts.natural_scrolling,
                style.natural,
                MouseStyle { natural, ..style },
            ),
            switch(
                texts.left_handed,
                style.left_handed,
                MouseStyle {
                    left_handed,
                    ..style
                },
            ),
        ]
    }

    fn chosen_layout(&self) -> Option<&KeyLayout> {
        self.preferences.input.keyboard.as_ref()?.layout.as_ref()
    }

    fn variants<'a>(&'a self, layout: &'a str) -> impl Iterator<Item = &'a LayoutChoice> {
        let layouts = self.preferences.input.layouts.iter();
        layouts.filter(move |one| one.layout.layout == layout)
    }

    pub(super) fn layout_name(&self, layout: Option<&KeyLayout>) -> String {
        let Some(layout) = layout else {
            return self.texts().settings.system_layout.into();
        };
        let mut layouts = self.preferences.input.layouts.iter();
        let known = layouts.find(|one| one.layout == *layout);
        // Another system can have others.
        known.map_or_else(|| layout.layout.clone(), |known| known.name.clone())
    }

    /// The row that chooses `layout`.
    fn layout_row(&self, label: &str, layout: Option<&KeyLayout>) -> Row {
        let style = self.preferences.input.keyboard.clone();
        let style = KeyboardStyle {
            layout: layout.cloned(),
            ..style.unwrap_or_default()
        };
        Row::new(label, Action::Finish(SettingsRequest::Keyboard(style)))
    }
}

/// A row for one of `all`, from the least to the most, which is row `index` of its page. Left and
/// right stop at the ends, and confirming goes round.
pub(super) fn level<T: Copy + PartialEq>(
    index: usize,
    label: &str,
    all: &[T],
    used: T,
    choose: impl Fn(T) -> SettingsRequest,
) -> Row {
    let at = all.iter().position(|one| *one == used).unwrap_or(0);
    let last = all.len() - 1;
    let step = |at: usize| {
        Some(Step {
            request: choose(all[at]),
            focus: index,
        })
    };
    let round = if at < last { at + 1 } else { 0 };
    Row {
        left: step(at.saturating_sub(1)),
        right: step((at + 1).min(last)),
        ..Row::new(label, Action::Request(choose(all[round])))
    }
    .control(ViewControl::Level { at, last })
}
