//! The collections the user made, and the lists of tracks in files among the music (ADR-0066).
//!
//! What a collection has in it is either picked by hand, each a single item or another
//! collection, or it is what a filter finds, never both. Another collection in it is a link:
//! it can be in several, and is deleted with none of them. No collection is in itself, not even
//! through others.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use crate::edits::{Edits, Target};
use crate::language::Texts;
use crate::layout::{Layout, Places, Which};
use crate::library::{KeptItem, Library, LibraryItem};
use crate::names::Names;
use crate::query::{Group, GroupKind, Query};

/// A list of tracks in a file, which Hub does not change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Playlist {
    /// What it is called.
    pub name: String,
    /// The file.
    pub file: PathBuf,
    /// The tracks, in order.
    pub tracks: Vec<KeptItem>,
}

impl Playlist {
    /// The collection it is.
    pub fn group(&self) -> Group {
        Group::Playlist {
            name: self.name.clone(),
            file: self.file.clone(),
        }
    }
}

/// Something the user picked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Member {
    /// A single item. It may not be there at the moment.
    Item(KeptItem),
    /// A collection, by the name its items give it.
    Collection(Group),
}

impl Member {
    /// Whether it is what `target` is about.
    pub(crate) fn is(&self, target: &Target) -> bool {
        match (self, target) {
            (Member::Item(item), Target::Item(id)) => item.id == *id,
            (Member::Collection(group), Target::Groups(groups)) => groups.contains(group),
            _ => false,
        }
    }
}

/// How it is said what is in a collection.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Contents {
    /// These, in this order.
    Picked(Vec<Member>),
    /// Whatever this finds.
    Filter(Query),
}

/// A collection that the user made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Own {
    /// What it was called when it was made. No other is made with it. A name the user gives it
    /// later is kept with those of other collections.
    pub name: String,
    /// What is in it.
    pub contents: Contents,
}

impl Own {
    /// The collection it is.
    pub fn group(&self) -> Group {
        Group::Own(self.name.clone())
    }

    /// What was picked for it, unless it is a filter.
    pub(crate) fn picked(&self) -> Option<&Vec<Member>> {
        match &self.contents {
            Contents::Picked(members) => Some(members),
            Contents::Filter(_) => None,
        }
    }

    /// Whether `target` was picked for it.
    pub(crate) fn has(&self, target: &Target) -> bool {
        let mut members = self.picked().into_iter().flatten();
        members.any(|member| member.is(target))
    }

    /// The names of the collections of the user that it takes something from.
    fn uses(&self) -> impl Iterator<Item = &String> {
        let (members, filter) = match &self.contents {
            Contents::Picked(members) => (&members[..], None),
            Contents::Filter(query) => (&[][..], query.group_filter()),
        };
        let groups = members.iter().filter_map(|member| match member {
            Member::Item(_) => None,
            Member::Collection(group) => Some(group),
        });
        groups.chain(filter).filter_map(|group| match group {
            Group::Own(name) => Some(name),
            _ => None,
        })
    }
}

/// Something to change about the user's collections. Each is given by the name it was made with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CollectionChange {
    /// Adds this to one that is picked by hand, last. It is made if there is none.
    Add(String, Target),
    /// Makes one that has this, by this name, or one like it if that is taken.
    New(String, Target),
    /// Exchanges the members at two places.
    Swap(String, usize, usize),
    /// Takes this out. A collection goes with the last that was in it.
    Remove(String, Target),
    /// Has it be what this finds. It is made if there is none.
    Filter(String, Query),
    /// Makes one that is what this finds, by this name, or one like it if that is taken.
    Save(String, Query),
    /// Deletes it, and nothing that is in it.
    Delete(String),
}

/// The collections the user made, in the order they were made.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Collections(Vec<Own>);

impl Collections {
    /// These, which were kept.
    pub fn new(collections: Vec<Own>) -> Self {
        Self(collections)
    }

    /// All of them.
    pub fn as_slice(&self) -> &[Own] {
        &self.0
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Own> {
        self.0.iter().find(|own| own.name == name)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut Own> {
        self.0.iter_mut().find(|own| own.name == name)
    }

    fn members(&mut self, name: &str) -> Option<&mut Vec<Member>> {
        match &mut self.get_mut(name)?.contents {
            Contents::Picked(members) => Some(members),
            Contents::Filter(_) => None,
        }
    }

    /// Whether something in the collection `name` comes from `other`, or it is that.
    pub(crate) fn leads_to(&self, name: &str, other: &str) -> bool {
        let mut seen = HashSet::new();
        let mut next = vec![name];
        while let Some(name) = next.pop() {
            if name == other {
                return true;
            }
            if seen.insert(name) {
                let uses = self.get(name).into_iter().flat_map(Own::uses);
                next.extend(uses.map(String::as_str));
            }
        }
        false
    }

    /// Whether `group` can be in the collection `name`, which must not come to be in itself.
    pub(crate) fn can_be_in(&self, group: &Group, name: &str) -> bool {
        match group {
            Group::Own(other) => !self.leads_to(other, name),
            _ => true,
        }
    }

    /// Adds `member` to `name`, which is made if there is none. Returns whether it is new there.
    pub(crate) fn add(&mut self, name: &str, member: Member) -> bool {
        if let Member::Collection(group) = &member
            && !self.can_be_in(group, name)
        {
            return false;
        }
        if self.get(name).is_none() {
            self.0.push(Own {
                name: name.into(),
                contents: Contents::Picked(vec![member]),
            });
            return true;
        }
        let Some(members) = self.members(name) else {
            return false;
        };
        let is_there = members.iter().any(|other| match (other, &member) {
            (Member::Item(one), Member::Item(other)) => one.id == other.id,
            (one, other) => one == other,
        });
        if !is_there {
            members.push(member);
        }
        !is_there
    }

    /// Exchanges the members of `name` at `one` and `other`.
    pub(crate) fn swap(&mut self, name: &str, one: usize, other: usize) -> bool {
        match self.members(name) {
            Some(members) if one.max(other) < members.len() => {
                members.swap(one, other);
                one != other
            }
            _ => false,
        }
    }

    /// Takes `target` out of `name`, which is gone with the last that was in it.
    pub(crate) fn remove(&mut self, name: &str, target: &Target) -> bool {
        let Some(members) = self.members(name) else {
            return false;
        };
        let count = members.len();
        members.retain(|member| !member.is(target));
        let is_new = members.len() != count;
        if members.is_empty() {
            self.delete(name);
        }
        is_new
    }

    /// Has `name` be what `query` finds.
    pub(crate) fn filter(&mut self, name: &str, query: Query) -> bool {
        if let Some(group) = query.group_filter()
            && !self.can_be_in(group, name)
        {
            return false;
        }
        let contents = Contents::Filter(query);
        match self.get_mut(name) {
            Some(own) if own.contents == contents => return false,
            Some(own) => own.contents = contents,
            None => self.0.push(Own {
                name: name.into(),
                contents,
            }),
        }
        true
    }

    /// Deletes `name`, which takes it out of all others. Those that had nothing else go too.
    pub(crate) fn delete(&mut self, name: &str) -> bool {
        let count = self.0.len();
        self.0.retain(|own| own.name != name);
        if self.0.len() == count {
            return false;
        }
        let target = Target::Groups(vec![Group::Own(name.into())]);
        let others = self.0.iter().filter(|own| own.has(&target));
        let others: Vec<_> = others.map(|own| own.name.clone()).collect();
        for other in others {
            self.remove(&other, &target);
        }
        true
    }

    /// These and a filter for each of `views`, from a Hub that kept those by themselves
    /// (ADR-0066), and `layout` with all of them where they were on the home tab. It can be done
    /// twice.
    pub fn with_views(
        mut self,
        views: &[Query],
        edits: &Edits,
        mut layout: Layout,
        texts: &Texts,
    ) -> (Self, Layout) {
        let names = Names::new(edits.renamed(), |_| true);
        let has_playlists = layout.has_shelf_for(GroupKind::Playlist);
        let playlists = self.0.iter().filter(|own| own.picked().is_some());
        let playlists = playlists.filter(|_| has_playlists).map(Own::group);
        let mut on_home: Vec<_> = playlists.collect();
        for view in views {
            let contents = Contents::Filter(view.clone());
            let same = self.0.iter().find(|own| own.contents == contents);
            let name = same.map(|own| own.name.clone()).unwrap_or_else(|| {
                let name = names.query(view).name(&names, texts);
                let name = self.free_name(&name, &names);
                self.filter(&name, view.clone());
                name
            });
            on_home.push(Group::Own(name));
        }
        for group in on_home {
            let which = Which::One(group);
            let places = layout.places_of(&which);
            layout.set_places(
                which,
                Places {
                    home: true,
                    ..places
                },
            );
        }
        (self, layout)
    }

    /// `name`, or that with a number if one was made with it already or is called that in `names`.
    pub(crate) fn free_name(&self, name: &str, names: &Names) -> String {
        let is_free = |name: &String| {
            let mut all = self.0.iter();
            all.all(|own| own.name != *name && names.shown(&own.group()).name() != Some(name))
        };
        let numbered = (2..).map(|number| format!("{name} ({number})"));
        let mut names = std::iter::once(name.to_string()).chain(numbered);
        names.find(is_free).unwrap_or_default()
    }
}

/// Items by their places in the library, in the order of the list they are in.
pub(crate) type Lists = Vec<(Group, Vec<usize>)>;

/// What is in the lists in `files`, which go by what `names` call them.
pub(crate) fn in_files(files: &[Playlist], library: &Library, names: &Names) -> Lists {
    let mut lists = Lists::new();
    for playlist in files {
        let tracks = playlist.tracks.iter();
        let items: Vec<_> = tracks
            .filter_map(|track| library.place_of(track.id))
            .collect();
        put(&mut lists, names.shown(&playlist.group()), &items);
    }
    lists
}

/// What is in each of the user's collections, through all levels: each item once, in the order
/// it comes in. They go by what `names` call them. The `library` has its items in the lists that
/// are in files, but not in these yet. The collections in `marks` are favorites.
pub(crate) fn flatten(
    own: &Collections,
    library: &Library,
    names: &Names,
    marks: &[Group],
) -> Lists {
    let mut groups: BTreeMap<Group, Vec<&LibraryItem>> = BTreeMap::new();
    for own in own.as_slice() {
        for member in own.picked().into_iter().flatten() {
            if let Member::Collection(group) = member {
                groups.insert(names.shown(group), Vec::new());
            }
        }
    }
    let is_marks = |own: &Own| matches!(&own.contents, Contents::Filter(q) if q.is_favorites());
    if own.as_slice().iter().any(is_marks) {
        groups.extend(marks.iter().map(|group| (names.shown(group), Vec::new())));
    }
    // In one go, as each would have to go through everything there is.
    if !groups.is_empty() {
        for item in library.items() {
            for group in Group::of(item) {
                if let Some(items) = groups.get_mut(&group) {
                    items.push(item);
                }
            }
        }
    }
    let groups = groups.into_iter().map(|(group, items)| {
        let items = Query::group(group.clone()).in_order(items);
        (group, places(&items, library))
    });
    let mut flat = Flat {
        own,
        library,
        names,
        marks,
        groups: groups.collect(),
        done: BTreeMap::new(),
        open: Vec::new(),
    };
    let mut lists = Lists::new();
    for own in own.as_slice() {
        let items = flat.items(&own.name);
        put(&mut lists, names.shown(&own.group()), &items);
    }
    lists
}

fn places(items: &[&LibraryItem], library: &Library) -> Vec<usize> {
    let places = items.iter().filter_map(|item| library.place_of(item.id));
    places.collect()
}

/// Adds those of `more` that are not in `items` yet.
fn merge(items: &mut Vec<usize>, more: &[usize]) {
    let mut seen: HashSet<_> = items.iter().copied().collect();
    items.extend(more.iter().copied().filter(|item| seen.insert(*item)));
}

/// Puts `items` into the list for `group`. Several can have been given the same name.
fn put(lists: &mut Lists, group: Group, items: &[usize]) {
    match lists.iter_mut().find(|(other, _)| *other == group) {
        Some((_, there)) => merge(there, items),
        None => lists.push((group, items.to_vec())),
    }
}

/// The user's collections being taken apart.
struct Flat<'a> {
    own: &'a Collections,
    library: &'a Library,
    names: &'a Names,
    /// The collections among the favorites, as they are kept.
    marks: &'a [Group],
    /// What is in the others that were picked.
    groups: BTreeMap<Group, Vec<usize>>,
    done: BTreeMap<String, Vec<usize>>,
    /// Those on the way to the one that is being looked at.
    open: Vec<String>,
}

impl Flat<'_> {
    fn items(&mut self, name: &str) -> Vec<usize> {
        if let Some(items) = self.done.get(name) {
            return items.clone();
        }
        // None can be made that is in itself, but a database can say so.
        if self.open.iter().any(|open| open == name) {
            return Vec::new();
        }
        let Some(own) = self.own.get(name) else {
            return Vec::new();
        };
        self.open.push(name.into());
        let mut items = Vec::new();
        match &own.contents {
            Contents::Picked(members) => {
                for member in members {
                    match member {
                        Member::Item(item) => items.extend(self.library.place_of(item.id)),
                        Member::Collection(group) => items.extend(self.within(group)),
                    }
                }
            }
            Contents::Filter(query) => items = self.found(query),
        }
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(*item));
        self.open.pop();
        self.done.insert(name.into(), items.clone());
        items
    }

    /// What is in `group`.
    fn within(&mut self, group: &Group) -> Vec<usize> {
        match group {
            Group::Own(name) => self.items(name),
            group => {
                let items = self.groups.get(&self.names.shown(group));
                items.cloned().unwrap_or_default()
            }
        }
    }

    /// What `query` finds, which is as it is kept.
    fn found(&mut self, query: &Query) -> Vec<usize> {
        let library = self.library;
        let mut found = Vec::new();
        if query.is_favorites() {
            let kind = query.content_kind();
            for group in self.marks {
                let items = self.within(group).into_iter();
                found.extend(
                    items.filter(|item| {
                        kind.is_none_or(|kind| kind == library.items()[*item].kind())
                    }),
                );
            }
        }
        let items = match query.group_filter() {
            // What is in which of these is only being found out.
            Some(Group::Own(name)) => {
                let items = self.items(name).into_iter();
                let items = items.map(|item| &library.items()[item]);
                query.choose(items.collect())
            }
            _ => self.names.query(query).run(library),
        };
        let items = places(&items, library);
        if !query.finds_works() {
            found.extend(items);
            return found;
        }
        let mut works = HashSet::new();
        for item in items {
            match library.work_at(item) {
                Some((work, _, all)) if works.insert(work) => found.extend(all),
                Some(_) => {}
                None => found.push(item),
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{ContentKind, ItemDetails};
    use crate::query::Sort;

    fn track(title: &str, album: Option<&str>) -> LibraryItem {
        let details = ItemDetails::Music {
            artist: None,
            album_artist: None,
            album: album.map(Into::into),
            disc: None,
            track: None,
        };
        LibraryItem::new(title, format!("/{title}.mp3"), None, details)
    }

    fn item(item: &LibraryItem) -> Member {
        Member::Item(item.kept())
    }

    fn own(name: &str) -> Member {
        Member::Collection(Group::Own(name.into()))
    }

    #[test]
    fn views_become_filters_where_they_were() {
        use crate::edits::{Edit, Field};
        use crate::language::Language;
        let texts = Language::English.texts();
        let console = |name: &str| Query::group(Group::System(name.into()));
        let show = Group::Show("Firefly".into());
        let views = [console("NES"), Query::group(show.clone()), console("SNES")];
        let own = Collections::new(vec![
            Own {
                name: "Games · NES".into(),
                contents: Contents::Picked(vec![Member::Collection(show.clone())]),
            },
            Own {
                name: "Kept".into(),
                contents: Contents::Filter(views[2].clone()),
            },
        ]);
        let mut edits = Edits::default();
        let named = Some(Edit::Text("Serenity".into()));
        edits.set(&Target::Groups(vec![show]), Field::Title, named);
        let layout = Layout::standard();
        let (all, arranged) = own.with_views(&views, &edits, layout, texts);
        let names: Vec<_> = all.0.iter().map(|own| own.name.as_str()).collect();
        let expected = ["Games · NES", "Kept", "Games · NES (2)", "Video · Serenity"];
        assert_eq!(names, expected);
        assert_eq!(all.0[3].contents, Contents::Filter(views[1].clone()));
        for own in &all.0 {
            assert!(arranged.places_of(&Which::One(own.group())).home);
        }
        // And again, if it was interrupted.
        let again = all
            .clone()
            .with_views(&views, &edits, arranged.clone(), texts);
        assert_eq!(again, (all, arranged));
    }

    #[test]
    fn something_is_in_a_collection_once_and_where_it_was_put() {
        let tracks = ["a", "b", "c"].map(|title| track(title, None));
        let [a, b, c] = tracks.each_ref();
        let mut collections = Collections::default();
        assert!(collections.add("x", item(b)) && collections.add("x", item(a)));
        assert!(!collections.add("x", item(b)) && collections.add("x", item(c)));
        let titles = |collections: &Collections| {
            let members = collections.get("x").unwrap().picked().unwrap().iter();
            let titles = members.map(|member| match member {
                Member::Item(item) => item.title.clone(),
                Member::Collection(group) => group.name().unwrap().to_uppercase(),
            });
            titles.collect::<Vec<_>>().join("")
        };
        assert_eq!(titles(&collections), "bac");
        assert!(collections.swap("x", 0, 2) && !collections.swap("x", 0, 3));
        assert_eq!(titles(&collections), "cab");
        let remove = Target::Item(a.id);
        assert!(collections.remove("x", &remove) && !collections.remove("x", &remove));

        // With another in it, which goes with its last item, and so does what has only that.
        assert!(collections.add("y", item(a)));
        assert!(collections.add("x", own("y")) && !collections.add("x", own("y")));
        assert!(collections.add("z", own("y")));
        assert_eq!(titles(&collections), "cbY");
        assert!(collections.remove("y", &remove));
        assert_eq!(titles(&collections), "cb");
        assert!(collections.get("y").is_none() && collections.get("z").is_none());
        assert!(collections.delete("x") && !collections.delete("x"));
        assert_eq!(collections, Collections::default());
    }

    #[test]
    fn no_collection_is_in_itself() {
        let a = track("a", None);
        let mut collections = Collections::default();
        for name in ["one", "two", "three"] {
            collections.add(name, item(&a));
        }
        assert!(!collections.add("one", own("one")));
        assert!(collections.add("one", own("two")) && collections.add("two", own("three")));
        assert!(!collections.add("three", own("one")) && !collections.add("three", own("two")));
        // Not through a filter either.
        let within = |name: &str| Query::group(Group::Own(name.into()));
        assert!(collections.filter("found", within("one")));
        assert!(!collections.add("three", own("found")));
        assert!(!collections.filter("found", within("found")));
        assert!(!collections.filter("three", within("found")));
        assert!(collections.filter("found", Query::default()));
        assert!(!collections.filter("found", Query::default()), "as it was");
        assert!(collections.add("three", own("found")));
        assert_eq!(collections.free_name("one", &Names::default()), "one (2)");

        // A database that says so all the same does no harm.
        let around = |name: &str, other: &str| Own {
            name: name.into(),
            contents: Contents::Picked(vec![own(other), item(&a)]),
        };
        let around = Collections::new(vec![around("x", "y"), around("y", "x")]);
        let library = Library::from_items(vec![a.clone()]);
        let lists = flatten(&around, &library, &Names::default(), &[]);
        assert!(lists.iter().all(|(_, items)| *items == [0]));
        assert!(around.leads_to("x", "x") && !around.leads_to("x", "z"));
    }

    #[test]
    fn collections_are_taken_apart_through_all_levels() {
        let tracks = [
            track("1", Some("L")),
            track("2", Some("L")),
            track("3", None),
            track("4", None),
        ];
        let mut library = Library::from_items(tracks.to_vec());
        let mut collections = Collections::default();
        let album = Group::Album {
            artist: None,
            album: "L".into(),
        };
        let file = Playlist {
            name: "f".into(),
            file: "/f.m3u".into(),
            tracks: vec![tracks[3].kept(), tracks[0].kept()],
        };
        collections.add("in", item(&tracks[2]));
        collections.add("in", Member::Collection(album));
        collections.add("out", item(&tracks[1]));
        collections.add("out", own("in"));
        collections.add("out", Member::Collection(file.group()));
        collections.add("out", item(&track("gone", None)));
        let within = Query::group(Group::Own("in".into()));
        collections.filter("sorted", within.clone().sorted(Sort::TitleDesc));
        collections.filter("games", Query::kind(Some(ContentKind::Game)));
        collections.filter("found", within.matching("3"));
        let names = Names::default();
        library.place(&in_files(&[file], &library, &names));
        let lists = flatten(&collections, &library, &names, &[]);
        let titles = lists.iter().map(|(group, items)| {
            let items = items.iter().map(|item| &*library.items()[*item].title);
            let items = items.collect::<Vec<_>>().join("");
            format!("{} {items}", group.name().unwrap())
        });
        let expected = ["in 312", "out 2314", "sorted 321", "games ", "found 3"];
        assert_eq!(titles.collect::<Vec<_>>(), expected);
    }
}
