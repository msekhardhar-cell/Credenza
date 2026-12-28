//! The scripts around a player, where Hub runs them itself.

use std::process::{Command, Stdio};

use hub_traits::{LaunchError, LaunchPlan};

/// The shell that runs scripts, and what comes before the script itself.
pub(crate) const SHELL: [&str; 2] = if cfg!(windows) {
    ["cmd.exe", "/C"]
} else {
    ["/bin/sh", "-c"]
};

fn command(plan: &LaunchPlan, script: &str) -> Command {
    let [shell, option] = SHELL;
    let mut command = Command::new(shell);
    command
        .args([option, script])
        .envs(plan.env_slice().iter().cloned())
        .stdin(Stdio::null());
    if let Some(folder) = plan.working_folder() {
        command.current_dir(folder);
    }
    command
}

/// Runs the script before the start to its end.
pub(crate) fn before(plan: &LaunchPlan) -> Result<(), LaunchError> {
    let Some(script) = &plan.own_scripts().before else {
        return Ok(());
    };
    match command(plan, script).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => {
            tracing::warn!(%status, "the script before the start failed");
            Err(LaunchError::Script)
        }
        Err(error) => Err(LaunchError::Spawn(error.to_string())),
    }
}

/// Starts the script after the start. Nobody waits for it.
pub(crate) fn started(plan: &LaunchPlan) {
    let Some(script) = &plan.own_scripts().started else {
        return;
    };
    match command(plan, script).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::error!(%error, "cannot run the script after the start"),
    }
}

/// Runs the script after the end to its own.
pub(crate) fn ended(plan: &LaunchPlan) {
    let Some(script) = &plan.own_scripts().ended else {
        return;
    };
    match command(plan, script).status() {
        Ok(status) if status.success() => {}
        Ok(status) => tracing::warn!(%status, "the script after the end failed"),
        Err(error) => tracing::error!(%error, "cannot run the script after the end"),
    }
}
