//! Comparing text the way a person looks for it: by its letters, whatever their case
//! and marks.

/// `text` in lower case and without diacritics, so that `Đất rừng` reads `dat rung`.
/// Letters of other scripts stay as they are.
pub(crate) fn fold(text: &str) -> String {
    folded(text).collect()
}

/// The characters of [`fold`], one at a time.
pub(crate) fn folded(text: &str) -> impl Iterator<Item = char> {
    let lower = text.chars().flat_map(char::to_lowercase);
    // Some systems write a letter and its marks apart, notably macOS in file names.
    let letters = lower.filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    letters.flat_map(|c| {
        let (first, second) = base(c);
        [Some(first), second].into_iter().flatten()
    })
}

/// The section of an alphabetical list that `text` is in: its first letter, or `#` for
/// digits and anything else.
pub(crate) fn initial(text: &str) -> String {
    let first = folded(text).next().filter(|c| c.is_alphabetic());
    first.map_or("#".into(), |c| c.to_uppercase().collect())
}

/// What a lower-case letter is written as without its marks: one letter, or two.
fn base(c: char) -> (char, Option<char>) {
    let letter = match c {
        'ß' => return ('s', Some('s')),
        'æ' => return ('a', Some('e')),
        'œ' => return ('o', Some('e')),
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | '\u{1ea0}'..='\u{1eb7}' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'đ' | 'ď' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | '\u{1eb8}'..='\u{1ec7}' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | '\u{1ec8}'..='\u{1ecb}' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | '\u{1ecc}'..='\u{1ee3}' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | '\u{1ee4}'..='\u{1ef1}' => {
            'u'
        }
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' | '\u{1ef2}'..='\u{1ef9}' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    };
    (letter, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_case_are_dropped() {
        assert_eq!(fold("Đất Rừng Phương Nam"), "dat rung phuong nam");
        // Every vowel of Vietnamese in every tone.
        let vowels = "àáảãạ ằắẳẵặă ầấẩẫậâ èéẻẽẹ ềếểễệê ìíỉĩị òóỏõọ ồốổỗộô ờớởỡợơ \
                      ùúủũụ ừứửữựư ỳýỷỹỵ";
        let plain = "aaaaa aaaaaa aaaaaa eeeee eeeeee iiiii ooooo oooooo oooooo \
                     uuuuu uuuuuu yyyyy";
        assert_eq!(fold(vowels), plain);
        assert_eq!(fold(&vowels.to_uppercase()), plain);
        assert_eq!(fold("Pokémon Straße Æon ŁÓDŹ"), "pokemon strasse aeon lodz");
        assert_eq!(fold("e\u{301}t"), "et", "written apart");
        assert_eq!(fold("進撃の巨人 2"), "進撃の巨人 2");
    }

    #[test]
    fn sections_are_letters_or_a_number_sign() {
        let sections = ["Ária", "zelda", "3DO", "(500) Days", ""].map(initial);
        assert_eq!(sections, ["A", "Z", "#", "#", "#"]);
    }
}
