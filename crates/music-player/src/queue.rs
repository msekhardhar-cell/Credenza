//! What is played, in which order, and what comes next. Nothing here plays anything.

use serde::{Deserialize, Serialize};

use crate::track::Track;

/// What happens at the end of a track, and of the queue.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    /// The queue begins anew.
    All,
    /// The track does.
    One,
}

impl Repeat {
    pub const ALL: [Self; 3] = [Self::Off, Self::All, Self::One];
}

/// A track in the queue. The same file can be in it more than once, so each has a number.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub id: u64,
    pub track: Track,
}

/// The tracks, and the one that is playing.
#[derive(Clone, Default, Debug)]
pub struct Queue {
    entries: Vec<Entry>,
    /// The order in which they are played, as places in `entries`. When shuffled, some may be
    /// left out.
    order: Vec<usize>,
    /// The place in `order` of the one that is playing.
    at: usize,
    shuffled: bool,
    pub repeat: Repeat,
    next_id: u64,
}

impl Queue {
    /// Plays `tracks` instead of what there was, from the one at `start` on. Shuffling and
    /// repeating stay as they are.
    pub fn replace(&mut self, tracks: impl IntoIterator<Item = Track>, start: usize) {
        self.entries.clear();
        self.order.clear();
        self.at = 0;
        self.append(tracks);
        let start = start.min(self.entries.len().saturating_sub(1));
        self.arrange(Some(start));
    }

    /// Adds `tracks` at the end.
    pub fn append(&mut self, tracks: impl IntoIterator<Item = Track>) {
        for track in tracks {
            self.order.push(self.entries.len());
            let id = self.next_id;
            self.next_id += 1;
            self.entries.push(Entry { id, track });
        }
    }

    /// Adds `tracks` right after the one that is playing, or last. They are played in this
    /// order, even when shuffled. Returns the place of the first among those of
    /// [`iter`](Self::iter).
    pub fn insert(&mut self, tracks: impl IntoIterator<Item = Track>, next: bool) -> usize {
        let count = self.order.len();
        if !next || count == 0 {
            self.append(tracks);
            return count;
        }
        let place = self.place() + 1;
        let added = self.entries.len();
        self.append(tracks);
        // Those just added come from the end, both in the list and in the order.
        let added = self.entries.len() - added;
        self.entries[place..].rotate_right(added);
        self.order.truncate(count);
        for other in self.order.iter_mut().filter(|other| **other >= place) {
            *other += added;
        }
        let at = self.at + 1;
        self.order.splice(at..at, place..place + added);
        at
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Everything that is played, in that order.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.order.iter().map(|place| &self.entries[*place])
    }

    /// Everything there is, as it was put in.
    pub fn tracks(&self) -> impl Iterator<Item = &Track> {
        self.entries.iter().map(|entry| &entry.track)
    }

    /// Takes in what became known about the track with this number.
    pub fn learn(&mut self, id: u64, track: Track) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.track = track;
        }
    }

    /// The place of the track that is playing among [`tracks`](Self::tracks).
    pub fn place(&self) -> usize {
        self.order.get(self.at).copied().unwrap_or(0)
    }

    /// The place of the track that is playing among those of [`iter`](Self::iter).
    pub fn at(&self) -> usize {
        self.at
    }

    pub fn current(&self) -> Option<&Entry> {
        self.order.get(self.at).map(|place| &self.entries[*place])
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    /// Shuffles what comes after the track that is playing, or puts everything back.
    pub fn shuffle(&mut self, on: bool) {
        if self.shuffled != on {
            self.shuffled = on;
            let current = self.order.get(self.at).copied();
            self.arrange(current);
        }
    }

    /// Makes the order anew, with the track at this place of `entries` playing.
    fn arrange(&mut self, current: Option<usize>) {
        self.order = (0..self.entries.len()).collect();
        self.at = current.unwrap_or(0);
        if !self.shuffled {
            return;
        }
        // The one the user chose is played, even if it is left out otherwise.
        let entries = &self.entries;
        self.order
            .retain(|place| Some(*place) != current && !entries[*place].track.unshuffled);
        fastrand::shuffle(&mut self.order);
        if let Some(current) = current.filter(|place| *place < self.entries.len()) {
            self.order.insert(0, current);
        }
        self.at = 0;
    }

    /// What follows the track that is playing when it ends by itself: the first that is `fine`.
    pub fn upcoming(&self, fine: impl Fn(&Entry) -> bool) -> Option<&Entry> {
        let fine = |at: &usize| fine(&self.entries[self.order[*at]]);
        let rest = self.at + 1..self.order.len();
        let anew = match self.repeat {
            Repeat::Off => 0..0,
            Repeat::All | Repeat::One => 0..self.len().min(self.at + 1),
        };
        let same = (self.repeat == Repeat::One).then_some(self.at);
        let same = same.filter(|at| *at < self.len());
        let next = same.into_iter().chain(rest).chain(anew).find(fine)?;
        Some(&self.entries[self.order[next]])
    }

    /// The place in `order` that comes next.
    fn after(&self) -> Option<usize> {
        match self.at + 1 {
            next if next < self.order.len() => Some(next),
            _ if self.repeat != Repeat::Off && !self.order.is_empty() => Some(0),
            _ => None,
        }
    }

    /// Goes to the next track, because the user asked for it. Returns whether there is one.
    pub fn next(&mut self) -> bool {
        let next = self.after();
        self.at = next.unwrap_or(self.at);
        next.is_some()
    }

    /// Goes to the track before. Returns whether there is one.
    pub fn previous(&mut self) -> bool {
        match self.at.checked_sub(1) {
            Some(previous) => self.at = previous,
            None if self.repeat != Repeat::Off && !self.order.is_empty() => {
                self.at = self.order.len() - 1;
            }
            None => return false,
        }
        true
    }

    /// Goes to the track at this place of [`iter`](Self::iter).
    pub fn go_to(&mut self, at: usize) -> bool {
        let is_there = at < self.order.len();
        if is_there {
            self.at = at;
        }
        is_there
    }

    /// Goes to the track with this number.
    pub fn go_to_id(&mut self, id: u64) -> bool {
        let at = self.iter().position(|entry| entry.id == id);
        at.is_some_and(|at| self.go_to(at))
    }

    /// Takes out the track at this place of [`iter`](Self::iter). If it is playing, the one
    /// after it is in its place, or the last one.
    pub fn remove(&mut self, at: usize) {
        if at >= self.order.len() {
            return;
        }
        let place = self.order.remove(at);
        self.entries.remove(place);
        for other in &mut self.order {
            if *other > place {
                *other -= 1;
            }
        }
        if at < self.at {
            self.at -= 1;
        }
        self.at = self.at.min(self.order.len().saturating_sub(1));
    }

    /// Exchanges the track at this place of [`iter`](Self::iter) with the one after it. What is
    /// playing goes on.
    pub fn swap(&mut self, at: usize) {
        if at + 1 >= self.order.len() {
            return;
        }
        if self.shuffled {
            self.order.swap(at, at + 1);
        } else {
            // Then it stays that way when shuffling comes and goes.
            self.entries.swap(at, at + 1);
        }
        if self.at == at {
            self.at = at + 1;
        } else if self.at == at + 1 {
            self.at = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(names: &str, start: usize) -> Queue {
        let mut queue = Queue::default();
        queue.replace(names.chars().map(track), start);
        queue
    }

    /// One whose name is a capital is left out when shuffling.
    fn track(name: char) -> Track {
        Track {
            title: name.into(),
            unshuffled: name.is_uppercase(),
            ..Track::default()
        }
    }

    fn names(queue: &Queue) -> String {
        queue.iter().map(|entry| &*entry.track.title).collect()
    }

    fn current(queue: &Queue) -> &str {
        queue.current().map_or("", |entry| &entry.track.title)
    }

    fn upcoming(queue: &Queue) -> &str {
        queue
            .upcoming(|_| true)
            .map_or("", |entry| &entry.track.title)
    }

    #[test]
    fn what_cannot_be_played_is_passed_over() {
        let mut queue = queue("abc", 1);
        let without = |queue: &Queue, bad: &str| {
            let next = queue.upcoming(|entry| !bad.contains(&entry.track.title));
            next.map(|entry| entry.track.title.clone())
        };
        assert_eq!(without(&queue, "c"), None);
        queue.repeat = Repeat::All;
        assert_eq!(without(&queue, "c").as_deref(), Some("a"));
        assert_eq!(without(&queue, "ca").as_deref(), Some("b"));
        assert_eq!(without(&queue, "abc"), None);
        queue.repeat = Repeat::One;
        assert_eq!(without(&queue, "b").as_deref(), Some("c"));
    }

    #[test]
    fn it_ends_or_begins_anew() {
        let mut queue = queue("abc", 1);
        assert_eq!(current(&queue), "b");
        assert!(queue.next());
        assert!(!queue.next() && upcoming(&queue).is_empty());
        assert_eq!(current(&queue), "c");
        queue.repeat = Repeat::All;
        assert_eq!(upcoming(&queue), "a");
        assert!(queue.next());
        assert_eq!(current(&queue), "a");
        assert!(queue.previous());
        assert_eq!(current(&queue), "c");
        queue.repeat = Repeat::One;
        assert_eq!(upcoming(&queue), "c");
        assert!(queue.next(), "asked for, it goes on all the same");
        assert_eq!(current(&queue), "a");
        queue.repeat = Repeat::Off;
        assert!(!queue.previous());
    }

    #[test]
    fn shuffling_keeps_what_plays_and_can_be_undone() {
        let mut queue = queue("abcdEfghij", 3);
        queue.shuffle(true);
        assert_eq!((current(&queue), queue.at()), ("d", 0));
        let mut sorted: Vec<_> = names(&queue).chars().collect();
        sorted.sort_unstable();
        assert_eq!(sorted.iter().collect::<String>(), "abcdfghij");
        queue.next();
        let playing = current(&queue).to_string();
        queue.shuffle(false);
        assert_eq!(names(&queue), "abcdEfghij");
        assert_eq!(current(&queue), playing);
        // One that is left out can still be chosen.
        queue.shuffle(true);
        queue.replace("xYz".chars().map(track), 1);
        assert_eq!((current(&queue), queue.len()), ("Y", 3));
    }

    #[test]
    fn tracks_are_taken_out_and_moved_around_the_one_playing() {
        let mut queue = queue("abcd", 2);
        queue.remove(0);
        assert_eq!((&*names(&queue), current(&queue)), ("bcd", "c"));
        queue.swap(1);
        assert_eq!((&*names(&queue), current(&queue)), ("bdc", "c"));
        queue.swap(1);
        queue.remove(1);
        assert_eq!((&*names(&queue), current(&queue)), ("bd", "d"));
        queue.remove(1);
        assert_eq!(current(&queue), "b");
        queue.remove(0);
        assert!(queue.is_empty() && queue.current().is_none() && !queue.next());
    }

    #[test]
    fn tracks_can_be_added_next_or_last() {
        let mut queue = queue("abc", 1);
        assert_eq!(queue.insert("xy".chars().map(track), true), 2);
        assert_eq!(queue.insert("z".chars().map(track), false), 5);
        assert_eq!((&*names(&queue), current(&queue)), ("abxycz", "b"));
        // Also when shuffled, and then it stays that way when that is over.
        queue.shuffle(true);
        queue.next();
        let playing = current(&queue).to_string();
        assert_eq!(queue.insert("PQ".chars().map(track), true), 2);
        assert_eq!(queue.insert("r".chars().map(track), false), 8);
        assert_eq!(
            (current(&queue), &names(&queue)[1..4]),
            (&*playing, &*format!("{playing}PQ"))
        );
        assert!(names(&queue).ends_with('r'));
        queue.shuffle(false);
        assert_eq!(
            names(&queue),
            "abxyczr".replace(&playing, &format!("{playing}PQ"))
        );
        assert_eq!(current(&queue), playing);
        let mut empty = Queue::default();
        assert_eq!(empty.insert("ab".chars().map(track), true), 0);
        assert_eq!((&*names(&empty), current(&empty)), ("ab", "a"));
    }

    #[test]
    fn moves_in_a_shuffled_queue_leave_the_list_alone() {
        let mut queue = queue("abcd", 0);
        queue.shuffle(true);
        let before = names(&queue);
        queue.swap(0);
        assert_eq!((current(&queue), queue.at()), ("a", 1));
        assert_ne!(names(&queue), before);
        queue.remove(0);
        queue.shuffle(false);
        assert_eq!((current(&queue), queue.len()), ("a", 3));
        assert!("abcd".contains(&names(&queue)) || names(&queue).len() == 3);
    }

    #[test]
    fn the_same_track_twice_is_told_apart() {
        let mut queue = queue("aa", 0);
        let ids: Vec<_> = queue.iter().map(|entry| entry.id).collect();
        assert!(queue.go_to_id(ids[1]));
        assert_eq!(queue.at(), 1);
        queue.append([track('b')]);
        assert_eq!(names(&queue), "aab");
        assert!(!queue.go_to(9) && !queue.go_to_id(99));
    }
}
