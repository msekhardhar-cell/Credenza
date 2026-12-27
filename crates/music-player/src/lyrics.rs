//! The lyrics of a track, and which line is sung when.

use std::time::Duration;

/// Tags of a file with lyrics that say something about it, and are not sung.
const ABOUT: [&str; 11] = [
    "ti", "ar", "al", "au", "lr", "by", "re", "ve", "tool", "length", "la",
];

/// A line, or several that are sung at once, such as one and its translation.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Line {
    at: Duration,
    text: String,
}

/// The lyrics of a track. There is at least one line with something in it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lyrics {
    lines: Vec<Line>,
    /// Whether it is known when each line is sung.
    timed: bool,
}

impl Lyrics {
    /// Those in `text`: lines as they are, or with times as in LRC files.
    pub fn parse(text: &str) -> Option<Self> {
        let mut timed = Vec::new();
        let mut plain = Vec::new();
        // In milliseconds, and how much earlier everything is sung.
        let mut offset = 0;
        for line in text.lines() {
            let mut rest = line.trim();
            let mut times = Vec::new();
            while let Some((tag, after)) = tag(rest) {
                if let Some(time) = time(tag) {
                    times.push(time);
                } else if let Some((name, value)) = tag.split_once(':') {
                    let name = name.trim().to_lowercase();
                    if name == "offset" {
                        offset = value.trim().parse().unwrap_or(0);
                    } else if !ABOUT.contains(&&*name) {
                        break;
                    }
                } else {
                    // Such as `[Chorus]`.
                    break;
                }
                rest = after.trim_start();
            }
            if times.is_empty() {
                // Nothing is left of a line that is only about the file.
                if !rest.is_empty() || line.trim().is_empty() {
                    plain.push(rest);
                }
                continue;
            }
            let text = without_words(rest);
            timed.extend(times.into_iter().map(|at| (at, text.clone())));
        }
        if timed.is_empty() {
            return Self::plain(&plain);
        }
        // Those at the same time stay in their order.
        timed.sort_by_key(|(at, _)| *at);
        let mut lines: Vec<Line> = Vec::new();
        for (at, text) in timed {
            let at = u64::try_from(at - offset).unwrap_or(0);
            let at = Duration::from_millis(at);
            match lines.last_mut() {
                Some(last) if last.at == at && !last.text.is_empty() => {
                    if !text.is_empty() {
                        last.text = format!("{}\n{text}", last.text);
                    }
                }
                _ => lines.push(Line { at, text }),
            }
        }
        let is_sung = lines.iter().any(|line| !line.text.is_empty());
        is_sung.then_some(Self { lines, timed: true })
    }

    /// Lines without times.
    fn plain(lines: &[&str]) -> Option<Self> {
        let is_sung = |line: &&str| !line.is_empty();
        let first = lines.iter().position(is_sung)?;
        let last = lines.iter().rposition(is_sung)?;
        let lines = lines[first..=last].iter().map(|text| Line {
            at: Duration::ZERO,
            text: (*text).into(),
        });
        Some(Self {
            lines: lines.collect(),
            timed: false,
        })
    }

    /// Those in a file, which can be in UTF-8 or UTF-16.
    pub fn of_file(bytes: &[u8]) -> Option<Self> {
        let wide = |of_pair: fn([u8; 2]) -> u16| {
            let pairs = bytes[2..].as_chunks::<2>().0.iter();
            let units: Vec<_> = pairs.map(|pair| of_pair(*pair)).collect();
            String::from_utf16_lossy(&units)
        };
        let text = match bytes {
            [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
            [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
            _ => String::from_utf8_lossy(bytes).into_owned(),
        };
        Self::parse(text.trim_start_matches('\u{feff}'))
    }

    pub fn is_timed(&self) -> bool {
        self.timed
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|line| &*line.text)
    }

    /// The place of the line that is sung at `position`. None before the first, and where
    /// nobody knows.
    pub fn line_at(&self, position: Duration) -> Option<usize> {
        self.begun(position).checked_sub(1)
    }

    /// When the line after the one at `position` begins.
    pub fn next_after(&self, position: Duration) -> Option<Duration> {
        let next = self.lines.get(self.begun(position));
        next.filter(|_| self.timed).map(|line| line.at)
    }

    /// How many lines have begun at `position`.
    fn begun(&self, position: Duration) -> usize {
        match self.timed {
            true => self.lines.partition_point(|line| line.at <= position),
            false => 0,
        }
    }
}

/// What is in the brackets that `text` begins with, and what comes after them.
fn tag(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix('[')?.split_once(']')
}

/// The time that is written as `01:02.34`, in milliseconds.
fn time(text: &str) -> Option<i64> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let (seconds, part) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    let number = |digits: &str| -> Option<i64> {
        let is_one = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        // More would be no time.
        (is_one && digits.len() <= 5).then(|| digits.parse().ok())?
    };
    let part = match part {
        "" => 0,
        // As a fraction, however many digits it has.
        digits => number(digits).and_then(|_| number(&format!("{digits:0<3}")[..3]))?,
    };
    Some((number(minutes)? * 60 + number(seconds)?) * 1000 + part)
}

/// `text` without the times of its words, as in `<00:12.00> word`.
fn without_words(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let (before, from) = rest.split_at(at);
        kept.push_str(before);
        let word = from[1..].split_once('>');
        if let Some((_, after)) = word.filter(|(inside, _)| time(inside).is_some()) {
            rest = after;
        } else {
            kept.push('<');
            rest = &from[1..];
        }
    }
    kept.push_str(rest);
    // What was around them leaves gaps.
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn timed(text: &str) -> Vec<(u64, String)> {
        let lyrics = Lyrics::parse(text).unwrap();
        assert!(lyrics.is_timed());
        let lines = lyrics.lines.into_iter();
        let lines = lines.map(|line| (u64::try_from(line.at.as_millis()).unwrap(), line.text));
        lines.collect()
    }

    #[test]
    fn times_are_read_however_they_are_written() {
        let text = "[ar:A]\n[00:01.5]Một\n[01:02.34] hai \n[00:03]b\n[00:04:050]c\n[00:05.1234]d";
        let expected = [
            (1500, "Một"),
            (3000, "b"),
            (4050, "c"),
            (5123, "d"),
            (62_340, "hai"),
        ];
        assert_eq!(timed(text), expected.map(|(at, text)| (at, text.into())));
    }

    #[test]
    fn a_line_can_be_sung_more_than_once_and_with_another() {
        let text = "[00:01.00][00:09.00]again\n[00:01.00]noch einmal\n[00:05.00]\nno time";
        let both = "again\nnoch einmal";
        let expected = [(1000, both), (5000, ""), (9000, "again")];
        assert_eq!(timed(text), expected.map(|(at, text)| (at, text.into())));
    }

    #[test]
    fn an_offset_makes_everything_earlier() {
        let text = "[offset:+500]\n[00:00.20]a\n[00:02.00]b";
        assert_eq!(timed(text), [(0, "a".into()), (1500, "b".into())]);
        let text = "[00:02.00]b\n[offset: -500]";
        assert_eq!(timed(text), [(2500, "b".into())]);
    }

    #[test]
    fn times_of_words_are_left_out() {
        let text = "[00:01.00]<00:01.00> I <00:01.50> <3 you <00:02.00>";
        assert_eq!(timed(text), [(1000, "I <3 you".into())]);
    }

    #[test]
    fn lyrics_without_times_stay_as_they_are() {
        let lyrics = Lyrics::parse("[ti:T]\n\n[Chorus]\n a \n\nb: [c]\n\n").unwrap();
        assert!(!lyrics.is_timed());
        let lines: Vec<_> = lyrics.lines().collect();
        assert_eq!(lines, ["[Chorus]", "a", "", "b: [c]"]);
        assert_eq!(lyrics.line_at(at(5000)), None);
        assert_eq!(lyrics.next_after(at(0)), None);
        for nothing in ["", " \n\n", "[ti:T]\n[ar:A]", "[00:01.00]\n[00:02.00] "] {
            assert_eq!(Lyrics::parse(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn the_line_that_is_sung_is_the_last_that_began() {
        let lyrics = Lyrics::parse("[00:01.00]a\n[00:02.00]b").unwrap();
        let lines = [0, 999, 1000, 1999, 2000, 90_000].map(|time| lyrics.line_at(at(time)));
        assert_eq!(lines, [None, None, Some(0), Some(0), Some(1), Some(1)]);
        let next = [0, 1000, 2000].map(|time| lyrics.next_after(at(time)));
        assert_eq!(next, [Some(at(1000)), Some(at(2000)), None]);
    }

    #[test]
    fn files_can_be_in_utf_8_and_utf_16() {
        let text = "[00:01.00]Trời ơi";
        let expected = Lyrics::parse(text).unwrap();
        let marked = format!("\u{feff}{text}");
        let little: Vec<_> = marked.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<_> = marked.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for bytes in [text.as_bytes(), marked.as_bytes(), &*little, &*big] {
            assert_eq!(Lyrics::of_file(bytes).unwrap(), expected);
        }
        assert_eq!(Lyrics::of_file(b"\xff\xfe"), None);
    }
}
