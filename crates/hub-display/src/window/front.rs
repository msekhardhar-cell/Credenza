//! Bringing a window to the front. A window cannot take the focus by itself; a new one can have
//! it, with what the system gave whoever asked for it.

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::platform::startup_notify::set_activation_token_env;
use slint::winit_030::winit::window::ActivationToken;
use slint_interpreter::{ComponentHandle, ComponentInstance};

/// Whether `window` is what the user is using now.
pub fn has_focus(window: &ComponentInstance) -> bool {
    let window = window.window();
    window.with_winit_window(|window| window.has_focus()) == Some(true)
}

/// How wide and high the screen is that `window` is on, in pixels.
pub fn screen_size(window: &ComponentInstance) -> Option<(u32, u32)> {
    let size = |window: &slint::winit_030::winit::window::Window| {
        let size = window.current_monitor()?.size();
        (size.width > 0 && size.height > 0).then_some((size.width, size.height))
    };
    window.window().with_winit_window(size).flatten()
}

/// How many pixels the system has for one of `window`.
pub fn scale(window: &ComponentInstance) -> Option<f64> {
    let window = window.window();
    window.with_winit_window(|window| window.scale_factor())
}

/// Lets the next window that is opened have the focus, by the `token` of the system.
pub fn let_next_have_focus(token: String) {
    set_activation_token_env(ActivationToken::from_raw(token));
}
