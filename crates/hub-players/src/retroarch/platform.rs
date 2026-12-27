//! What the file of a libretro core is called on each platform. That stays an explicit input,
//! never a hidden read of the host.

/// The platform a libretro core file is built for, which decides its extension.
///
/// Libretro cores are dynamic libraries named `{base}_libretro.{ext}`, and only
/// the extension differs across targets. The launch builder takes this as an
/// argument so a plan for any platform can be produced and asserted from any
/// build; [`host`](CorePlatform::host) gives the adapter the running target
/// when it just wants "this machine".
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CorePlatform {
    /// Linux — cores end in `.so`.
    Linux,
    /// Windows — cores end in `.dll`.
    Windows,
}

impl CorePlatform {
    /// The dynamic-library extension libretro cores use on this platform, with
    /// no leading dot.
    pub const fn dylib_extension(self) -> &'static str {
        match self {
            CorePlatform::Linux => "so",
            CorePlatform::Windows => "dll",
        }
    }

    /// The on-disk filename of the core with base name `core_base` on this
    /// platform, e.g. `snes9x` → `snes9x_libretro.so`.
    pub fn core_filename(self, core_base: &str) -> String {
        format!("{core_base}_libretro.{}", self.dylib_extension())
    }

    /// The base name of the core in the file called `name`, if it is one:
    /// the reverse of [`core_filename`](Self::core_filename).
    pub fn core_base(self, name: &str) -> Option<&str> {
        let name = name.strip_suffix(self.dylib_extension())?;
        let base = name.strip_suffix("_libretro.")?;
        (!base.is_empty()).then_some(base)
    }

    /// The platform this build is running on.
    ///
    /// A convenience for the adapter, which launches on the real machine.
    /// Anything other than Windows is treated as Linux, matching the
    /// `.so` convention used across the project's Linux-family targets.
    pub fn host() -> Self {
        if cfg!(target_os = "windows") {
            CorePlatform::Windows
        } else {
            CorePlatform::Linux
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_files_are_recognized() {
        let base = |name| CorePlatform::Linux.core_base(name);
        assert_eq!(base("snes9x_libretro.so"), Some("snes9x"));
        for other in ["snes9x_libretro.dll", "snes9x.so", "_libretro.so"] {
            assert_eq!(base(other), None);
        }
    }

    #[test]
    fn core_filename_uses_the_platform_extension() {
        assert_eq!(
            CorePlatform::Linux.core_filename("snes9x"),
            "snes9x_libretro.so"
        );
        assert_eq!(
            CorePlatform::Windows.core_filename("snes9x"),
            "snes9x_libretro.dll"
        );
    }
}
