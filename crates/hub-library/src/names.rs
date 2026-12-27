//! Reading meaning out of file names.

/// A plausible release year in `text`.
pub fn parse_year(text: &str) -> Option<u32> {
    let digits = text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
    let year = digits.then(|| text.parse().ok()).flatten()?;
    (1900..2100).contains(&year).then_some(year)
}

/// The year a date such as `1995-03-11` or `19950311T000000` starts with.
pub fn leading_year(date: &str) -> Option<u32> {
    parse_year(date.get(..4)?)
}

/// Splits a name at its first bracketed tag: `Title (USA) [!]` gives `Title`
/// and the tags `USA` and `!`. A name that is nothing but tags keeps itself as
/// the title.
pub fn split_tags(name: &str) -> (&str, Vec<&str>) {
    let first = name.find(['(', '[', '{']).unwrap_or(name.len());
    let title = name[..first].trim();
    let tags = name[first..]
        .split(['(', ')', '[', ']', '{', '}'])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .collect();
    if title.is_empty() {
        (name.trim(), tags)
    } else {
        (title, tags)
    }
}

/// Undoes the use of dots or underscores for spaces, in a name with no spaces.
pub fn despace(name: &str) -> String {
    if name.contains(' ') {
        name.into()
    } else {
        name.replace(['.', '_'], " ").trim().into()
    }
}

/// Splits leading digits off `text`: `01 - Title` gives `1` and `Title`. The
/// number must be followed by a separator, so `2001` alone or `7th` is a title.
pub fn leading_number(text: &str) -> Option<(u32, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit())?;
    let number = text[..end].parse().ok()?;
    let rest = &text[end..];
    let title = rest.trim_start_matches([' ', '-', '.', '_']);
    (title.len() < rest.len() && !title.is_empty()).then_some((number, title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years() {
        assert_eq!(parse_year("1995"), Some(1995));
        assert_eq!(parse_year("1080"), None);
        assert_eq!(parse_year("199"), None);
        assert_eq!(leading_year("19950311T000000"), Some(1995));
        assert_eq!(leading_year("né"), None);
    }

    #[test]
    fn tags() {
        assert_eq!(split_tags("A (USA) [!]"), ("A", vec!["USA", "!"]));
        assert_eq!(split_tags("Plain"), ("Plain", vec![]));
        assert_eq!(split_tags("(500) Days").0, "(500) Days");
        assert_eq!(split_tags("Broken (USA"), ("Broken", vec!["USA"]));
    }

    #[test]
    fn numbers_and_spacing() {
        assert_eq!(leading_number("01 - Title"), Some((1, "Title")));
        assert_eq!(leading_number("3. X"), Some((3, "X")));
        assert_eq!(leading_number("7th Element"), None);
        assert_eq!(leading_number("1999"), None);
        assert_eq!(despace("The.Movie"), "The Movie");
        assert_eq!(despace("Mr. Robot"), "Mr. Robot");
    }
}
