//! RetroArch's own configuration files, and what it says about its cores, in the same form.

use hub_core::System;

/// The value of `key` in a file of lines such as `key = "value"`, unless it is empty.
pub fn value<'a>(file: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = file.lines().filter_map(|line| line.split_once('='));
    let (_, value) = lines.find(|(name, _)| name.trim() == key)?;
    let value = value.trim();
    let value = match value.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => value.split('#').next().unwrap_or_default().trim(),
    };
    (!value.is_empty()).then_some(value)
}

/// What the `.info` file of a core says about it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct CoreInfo {
    /// Its name.
    pub name: Option<String>,
    /// The systems whose games it plays, as far as Hub knows them.
    pub systems: Vec<System>,
}

impl CoreInfo {
    /// Reads the contents of an `.info` file.
    pub fn parse(file: &str) -> Self {
        let databases = value(file, "database").unwrap_or_default();
        let mut systems: Vec<_> = databases.split('|').filter_map(System::from_name).collect();
        let mut seen = Vec::new();
        systems.retain(|system| {
            let is_new = !seen.contains(system);
            seen.push(*system);
            is_new
        });
        Self {
            name: value(file, "corename").map(String::from),
            systems,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_found_by_their_key() {
        let file = "# video_shader_dir = \"/no\"\n\
                    video_shader_dir = \"~/a b\"\n\
                    plain = 3 # three\n\
                    libretro_directory_old = \"/old\"\n\
                    libretro_directory = \"\"\n";
        assert_eq!(value(file, "video_shader_dir"), Some("~/a b"));
        assert_eq!(value(file, "plain"), Some("3"));
        assert_eq!(value(file, "libretro_directory"), None);
        assert_eq!(value(file, "other"), None);
    }

    #[test]
    fn a_core_says_what_it_plays() {
        let file = "display_name = \"Nintendo - Game Boy Advance (mGBA)\"\n\
                    corename = \"mGBA\"\n\
                    database = \"Nintendo - Game Boy|Nintendo - Game Boy Color|\
                    Nintendo - Game Boy Advance|Something - Else\"\n";
        let info = CoreInfo::parse(file);
        assert_eq!(info.name.as_deref(), Some("mGBA"));
        assert_eq!(info.systems, [System::GameBoy, System::GameBoyAdvance]);
        assert_eq!(CoreInfo::parse(""), CoreInfo::default());
    }
}
