//! Recognizing the same title in different spellings.

/// `title` reduced to what identifies it: lowercase words, without punctuation
/// or articles. `Legend of Zelda, The` and `The Legend of Zelda` agree.
pub fn normalize(title: &str) -> String {
    let lower = title.to_lowercase().replace(['\'', '’'], "");
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let significant: Vec<_> = words
        .iter()
        .copied()
        .filter(|word| !matches!(*word, "the" | "a" | "an" | "and"))
        .collect();
    // `The The` is still something.
    if significant.is_empty() {
        words.join(" ")
    } else {
        significant.join(" ")
    }
}

/// Whether two titles name the same thing.
pub fn same(a: &str, b: &str) -> bool {
    let a = normalize(a);
    !a.is_empty() && a == normalize(b)
}

/// The single element of `matches`; several mean it is unclear which is right.
pub fn only<T>(matches: impl IntoIterator<Item = T>) -> Option<T> {
    let mut matches = matches.into_iter();
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

/// The one of `candidates` that must be meant, all having the right title. With
/// a year, that is the closest within a year, as releases differ by country;
/// without one, the only candidate.
pub fn unambiguous<T>(
    candidates: Vec<T>,
    wanted: Option<u32>,
    year_of: impl Fn(&T) -> Option<u32>,
) -> Option<T> {
    let Some(wanted) = wanted else {
        return only(candidates);
    };
    let distance = |candidate: &T| year_of(candidate).map(|year| year.abs_diff(wanted));
    let closest = candidates.iter().filter_map(&distance).min()?;
    let near = candidates
        .into_iter()
        .filter(|candidate| closest <= 1 && distance(candidate) == Some(closest));
    only(near)
}

/// Splits `Show (2002)` into its title and year.
pub fn split_year(name: &str) -> (&str, Option<u32>) {
    let split = || {
        let (title, rest) = name.rsplit_once(" (")?;
        let digits = rest.strip_suffix(')').filter(|digits| digits.len() == 4)?;
        Some((title, digits.parse().ok()?))
    };
    split().map_or((name, None), |(title, year)| (title, Some(year)))
}

/// A title as a search query. File names replace a colon by a dash, which a
/// search engine takes as something to look for.
pub fn query(title: &str) -> String {
    encode(&title.replace(" - ", " "))
}

/// The year at the start of a `YYYY-MM-DD` date.
pub fn year(date: &str) -> Option<u32> {
    date.get(..4)?.parse().ok()
}

/// Plain text from a fragment of HTML; `None` if there is none.
pub fn plain_text(html: &str) -> Option<String> {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                // Paragraphs must not run into each other.
                text.push('\u{0}');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text
        .replace(".\u{0}", ". ")
        .replace('\u{0}', "")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// `text` percent-encoded for use in a URL.
pub fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(byte.into());
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_title_agree() {
        assert!(same("Legend of Zelda, The", "The Legend of Zelda"));
        assert!(same("Law & Order", "Law and Order"));
        assert!(same("Demon’s Crest", "Demons Crest"));
        assert!(same("The The", "the the"));
        assert!(!same("Final Fantasy", "Final Fantasy II"));
        assert!(!same("???", "!!!"), "nothing left to compare");
    }

    #[test]
    fn years_settle_what_titles_leave_open() {
        let pick = |wanted| unambiguous(vec![1978, 2003, 2024], wanted, |year| Some(*year));
        assert_eq!(pick(Some(2003)), Some(2003));
        assert_eq!(pick(Some(2004)), Some(2003));
        assert_eq!(pick(Some(1990)), None);
        assert_eq!(pick(None), None);
        assert_eq!(
            unambiguous(vec![1978], None, |year| Some(*year)),
            Some(1978)
        );

        assert_eq!(split_year("The Office (2005)"), ("The Office", Some(2005)));
        assert_eq!(split_year("Extras (UK)"), ("Extras (UK)", None));
        assert_eq!(query("Avatar - The Last"), "Avatar%20The%20Last");
    }

    #[test]
    fn html_becomes_text() {
        let html = "<p>One.</p><p>Two &amp; <i>th</i>ree.</p>";
        assert_eq!(plain_text(html).as_deref(), Some("One. Two & three."));
        assert_eq!(plain_text("<p> </p>"), None);
    }

    #[test]
    fn urls_are_encoded() {
        assert_eq!(encode("A&B (é).png"), "A%26B%20%28%C3%A9%29.png");
    }
}
