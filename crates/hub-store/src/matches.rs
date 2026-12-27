//! Which entries of online services the user said things are (ADR-0031).

use hub_core::{Entry, KeptItem, Match, Matches, Scope, Service, Target};

use crate::items::keep_item;
use crate::stored::{StoredScope, service_key};
use crate::{Store, StoreError};

impl Store {
    /// Everything the user said about entries. What cannot be understood is left out.
    pub fn matches(&self) -> Result<Matches, StoreError> {
        let rows = self.read(|connection| {
            let mut rows =
                connection.prepare("SELECT scope, service, entry, title FROM chosen_match")?;
            let rows = rows.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
            rows.collect::<Result<Vec<(String, String, Option<String>, String)>, _>>()
        })?;
        let mut matches = Matches::default();
        for (scope, service, entry, title) in rows {
            let target = match StoredScope::read(&scope) {
                Some(Scope::Item(id)) => Some(Target::Item(id)),
                Some(Scope::Group(group)) => Some(Target::Groups(vec![group])),
                Some(Scope::Kind(_)) | None => None,
            };
            let mut services = Service::ALL.into_iter();
            let known = services.find(|known| service_key(*known) == service);
            let (Some(target), Some(known)) = (target, known) else {
                tracing::warn!(scope, service, "an entry was chosen for something unknown");
                continue;
            };
            let to = entry.map_or(Match::Nothing, |id| Match::Entry(Entry { id, title }));
            matches.set(&target, known, Some(to));
        }
        Ok(matches)
    }

    /// Stores what the user said `target` is at `service`; `None` to forget it. If it is an
    /// item, that is `item`.
    pub fn set_match(
        &self,
        target: &Target,
        item: Option<KeptItem>,
        service: Service,
        to: Option<&Match>,
    ) {
        let scopes: Vec<_> = match target {
            Target::Item(id) => vec![StoredScope::text(&Scope::Item(*id))],
            Target::Groups(groups) => {
                let scopes = groups.iter().cloned().map(Scope::Group);
                scopes.map(|scope| StoredScope::text(&scope)).collect()
            }
        };
        let (service, to) = (service_key(service), to.cloned());
        self.change(move |transaction| {
            if let (Some(item), Some(_)) = (&item, &to) {
                keep_item(transaction, item)?;
            }
            for scope in &scopes {
                let (entry, title) = match &to {
                    None => {
                        let forget = "DELETE FROM chosen_match WHERE scope = ?1 AND service = ?2";
                        transaction.execute(forget, (scope, service))?;
                        continue;
                    }
                    Some(Match::Nothing) => (None, ""),
                    Some(Match::Entry(entry)) => (Some(&entry.id), entry.title.as_str()),
                };
                transaction.execute(
                    "INSERT OR REPLACE INTO chosen_match (scope, service, entry, title)
                     VALUES (?1, ?2, ?3, ?4)",
                    (scope, service, entry, title),
                )?;
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{ContentKind, Group, ItemId};

    use super::*;

    #[test]
    fn entries_are_read_again() {
        let store = Store::in_memory().unwrap();
        let id = ItemId::new(u64::MAX);
        let item = KeptItem {
            id,
            kind: ContentKind::Game,
            path: "/a.sfc".into(),
            title: "A".into(),
        };
        let shows = ["A", "B"].map(|name| Group::Show(name.into()));
        let entry = Match::Entry(Entry {
            id: "A (USA)".into(),
            title: "A".into(),
        });
        let shows = Target::Groups(shows.into());
        let item = Some(item);
        let mut matches = Matches::default();
        let all = [
            (Target::Item(id), &item, Service::Libretro, Some(entry)),
            (Target::Item(id), &item, Service::Rawg, Some(Match::Nothing)),
            (shows.clone(), &None, Service::TvMaze, Some(Match::Nothing)),
        ];
        for (target, item, service, to) in all {
            store.set_match(&target, item.clone(), service, to.as_ref());
            matches.set(&target, service, to);
        }
        assert_eq!(store.matches().unwrap(), matches);
        store.set_match(&shows, None, Service::TvMaze, None);
        matches.set(&shows, Service::TvMaze, None);
        assert_eq!(store.matches().unwrap(), matches);
    }
}
