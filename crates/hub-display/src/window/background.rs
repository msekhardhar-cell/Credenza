//! The window under a game that has a part of the screen: a picture, and nothing else (ADR-0088).

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use slint_interpreter::{ComponentHandle, ComponentInstance, Value};

use crate::window::boot;

/// Opens the window from the `ui` directory with the `picture`, or with none if that is not to be
/// read. It has the size that whoever shows it says.
pub fn open(ui: &Path, picture: Option<&Path>) -> Result<ComponentInstance> {
    let window = boot::compile(ui, "background.slint", "BackgroundWindow")?;
    let picture = picture.and_then(|path| {
        let picture = slint::Image::load_from_path(path);
        picture
            .inspect_err(|error| tracing::warn!(path = %path.display(), %error, "no picture"))
            .ok()
    });
    if let Some(picture) = picture {
        let set = window.set_property("picture", Value::Image(picture));
        set.map_err(|error| anyhow!("background.slint has no picture: {error:?}"))?;
    }
    window.show().context("showing the background")?;
    Ok(window)
}

#[cfg(test)]
mod tests {
    use slint_interpreter::Compiler;

    use crate::theme::ui;

    #[test]
    fn the_window_compiles() {
        let mut compiler = Compiler::default();
        compiler.set_edition((1, 19));
        let file = ui::source().join("background.slint");
        let compiled = spin_on::spin_on(compiler.build_from_path(file));
        let errors: Vec<_> = compiled.diagnostics().map(|e| e.to_string()).collect();
        assert_eq!(errors, [""; 0]);
        assert!(compiled.component("BackgroundWindow").is_some());
    }
}
