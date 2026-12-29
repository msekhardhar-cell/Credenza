//! Games for the PC: programs that the user added, which play themselves (ADR-0079).

use std::path::Path;

use hub_traits::LaunchPlan;

use crate::emulator::{GAMEPADS_VARIABLE, words};

/// How `program` is started with `arguments`, as the user wrote them. `gamepad_mappings` say where
/// the buttons of gamepads are, as SDL writes it.
///
/// It runs as it does without Hub: as a program of the system, and with its files where they
/// always are.
pub fn launch_plan(program: &Path, arguments: &str, gamepad_mappings: &[String]) -> LaunchPlan {
    let mut plan = LaunchPlan::new(program).args(words(arguments)).of_system();
    // It may look for its files where it is started.
    if let Some(folder) = program.parent() {
        plan = plan.in_folder(folder);
    }
    if gamepad_mappings.is_empty() {
        return plan;
    }
    plan.env(GAMEPADS_VARIABLE, gamepad_mappings.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_started_by_itself_in_its_folder() {
        let ninja = Path::new("/my games/ninja/ninja");
        let plan = launch_plan(ninja, "--name \"a b\" {game}", &["03,A,a:b0".into()]);
        assert_eq!(plan.program(), ninja);
        assert_eq!(plan.args_slice(), ["--name", "a b", "{game}"]);
        assert_eq!(plan.working_folder(), Some(Path::new("/my games/ninja")));
        assert!(plan.is_of_system());
        let pads = ("SDL_GAMECONTROLLERCONFIG".into(), "03,A,a:b0".into());
        assert_eq!(plan.env_slice(), [pads]);
        assert!(launch_plan(ninja, "", &[]).env_slice().is_empty());
    }
}
