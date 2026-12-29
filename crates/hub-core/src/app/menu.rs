//! The menu of the focused card.

use crate::collections::Own;
use crate::edits::Target;
use crate::layout::Which;
use crate::query::{Collection, Group};
use crate::settings::{Choice, Lists, OwnList, SettingsRequest, Subject};
use crate::view::{ViewMenu, Zone};

use super::cards::CardRef;
use super::{AppState, Card, Effect};

impl AppState {
    /// Whether a menu is over the cards.
    pub(super) fn in_menu(&self) -> bool {
        self.settings.menu().is_some()
    }

    /// Opens the menu of the focused item or collection, or closes the one that is open.
    pub(super) fn toggle_menu(&mut self) -> Option<Effect> {
        if self.settings.is_first_start() {
            return self.after_first_start();
        }
        if self.in_menu() {
            self.settings.reset();
            return None;
        }
        if self.zone != Zone::Grid {
            return None;
        }
        if self.on_captures() {
            let capture = self.captures.get(self.focused())?;
            self.settings.open_capture_menu(capture);
            return None;
        }
        match self.focused_target() {
            Some(target) => {
                let subject = self.subject(&target)?;
                self.settings.open_menu(subject);
            }
            None => {
                let CardRef::Collection(collection) = self.card(self.focused())? else {
                    return None;
                };
                let which = Which::of(&collection.query)?;
                self.settings
                    .open_fixed_menu(collection.title.clone(), which);
            }
        }
        self.in_menu()
            .then_some(Effect::Settings(SettingsRequest::Refresh))
    }

    /// Shows what can be set up at the first start, over the page that is open.
    pub fn open_first_start(&mut self) {
        self.settings.open_first_start();
        self.zone = Zone::Grid;
    }

    fn after_first_start(&mut self) -> Option<Effect> {
        let outcome = self.settings.end_first_start();
        self.after_settings(outcome)
    }

    /// The open menu. The card it is about can be gone from the screen because of what was
    /// chosen in it, and the cover of another one is not for it.
    pub(super) fn view_menu(&self) -> Option<ViewMenu> {
        let mut menu = self.settings.view_menu()?;
        menu.of_card &= match self.card(self.focused()) {
            Some(CardRef::Item(id)) => self.settings.menu_target() == Some(&Target::Item(id)),
            Some(CardRef::Collection(collection)) => self.is_menu_of(collection),
            Some(CardRef::Capture(_)) => true,
            None => false,
        };
        Some(menu)
    }

    /// Whether the open menu is about `collection`.
    pub(super) fn is_menu_of(&self, collection: &Collection) -> bool {
        let query = &collection.query;
        match (self.settings.menu_target(), query.group_filter()) {
            (Some(Target::Groups(groups)), Some(group)) => {
                groups.iter().any(|one| self.names.shown(one) == *group)
            }
            (None, None) => {
                let fixed = self.settings.menu_fixed();
                fixed.is_some() && fixed == Which::of(query).as_ref()
            }
            _ => false,
        }
    }

    /// The focused item or collection. Neither everything of a type nor the favorites are one.
    pub(super) fn focused_target(&self) -> Option<Target> {
        match self.card(self.focused())? {
            CardRef::Item(id) => Some(Target::Item(id)),
            CardRef::Capture(_) => None,
            CardRef::Collection(collection) => {
                let group = collection.query.group_filter()?;
                Some(Target::Groups(self.names.origins(group)))
            }
        }
    }

    /// What a menu about `target` has to know.
    pub(super) fn subject(&self, target: &Target) -> Option<Subject> {
        let (layers, names) = (&self.layers, &self.names);
        let mut subject = match target {
            Target::Item(id) => {
                let item = self.library.get(*id)?;
                let mut subject = Subject::item(item, layers, names);
                subject.start = Some(self.start_of(item));
                subject
            }
            Target::Groups(groups) => {
                let shown = names.shown(groups.first()?);
                let collection = self.catalog.get(&shown, None)?;
                let mut found = Collection::overview_of(&shown, &self.library);
                layers.follow_files(&names.origins(&shown), &mut found);
                let mut subject =
                    Subject::group(&shown, collection, &found, layers, names, self.texts());
                subject.start = self.start_of_group(&shown);
                subject
            }
        };
        subject.lists = self.lists(target);
        Some(subject)
    }

    /// What `target` has to do with the user's collections.
    fn lists(&self, target: &Target) -> Lists {
        let all = &self.layers.own;
        // Two that were given the same name cannot be changed as one.
        let named = |groups: &[Group]| match groups {
            [Group::Own(name)] => all.get(name),
            _ => None,
        };
        let groups = match target {
            Target::Item(_) => &[][..],
            Target::Groups(groups) => groups,
        };
        let own = named(groups);
        let title = |own: &Own| self.names.shown(&own.group()).title(self.texts());
        let picked = all.as_slice().iter().filter(|other| {
            let mut groups = groups.iter();
            other.picked().is_some() && groups.all(|group| all.can_be_in(group, &other.name))
        });
        let others = picked.map(|other| Choice {
            name: other.name.clone(),
            title: title(other),
            has_it: other.has(target),
        });
        let taken = all.as_slice().iter();
        let taken = taken.filter(|other| !groups.contains(&other.group()));
        let within = self.open.as_ref().and_then(|open| {
            let origins = self.names.origins(open.query.group_filter()?);
            named(&origins).filter(|own| own.has(target))
        });
        Lists {
            others: others.collect(),
            taken: taken.map(title).collect(),
            own: own.map(|own| OwnList {
                name: own.name.clone(),
                members: self.members(own),
            }),
            within: within.map(|own| own.name.clone()),
        }
    }

    /// What was picked for `own` and is there: its place, and what it is called.
    fn members(&self, own: &Own) -> Vec<(usize, String)> {
        let members = own.picked().into_iter().flatten().enumerate();
        let titles = members.filter_map(|(place, member)| {
            let title = match self.card_of(member, None)? {
                Card::Item(id) => self.library.get(id)?.title.clone(),
                Card::Collection(collection) => collection.title,
            };
            Some((place, title))
        });
        titles.collect()
    }
}
