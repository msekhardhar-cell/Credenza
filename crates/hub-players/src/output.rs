//! Having a player play on the device that is chosen for everything (ADR-0046).

use hub_core::Output;
use hub_traits::LaunchPlan;

/// The variables that say it to whatever plays through PipeWire, which on Linux are programs with
/// ALSA too, and to whatever plays through PulseAudio. Both play on the usual device if that one
/// is not there.
const VARIABLES: [&str; 2] = ["PIPEWIRE_NODE", "PULSE_SINK"];

/// Has what `plan` starts play on `output`, if there is one that the system can be told.
pub fn play_on(plan: LaunchPlan, output: Option<&Output>) -> LaunchPlan {
    let node = output.and_then(|output| output.node.as_ref());
    node.map_or(plan.clone(), |node| {
        VARIABLES
            .iter()
            .fold(plan, |plan, variable| plan.env(*variable, node))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_is_told_what_the_system_calls_the_device() {
        let output = |node: Option<&str>| Output {
            name: "Headphones".into(),
            node: node.map(Into::into),
            port: None,
        };
        let told = |output: Option<&Output>| {
            let plan = play_on(LaunchPlan::new("/bin/true"), output);
            plan.env_slice().to_vec()
        };
        let both = ["PIPEWIRE_NODE", "PULSE_SINK"].map(|name| (name.into(), "alsa.1".into()));
        assert_eq!(told(Some(&output(Some("alsa.1")))), both);
        assert_eq!(told(Some(&output(None))), []);
        assert_eq!(told(None), []);
    }
}
