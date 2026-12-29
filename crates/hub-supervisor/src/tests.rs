//! What a player can do, tried on real processes.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use hub_traits::{Ended, Scripts};

use super::*;

/// Longer than anything here takes, even on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

/// A player, and what is reported of it.
struct Player {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
}

impl Player {
    fn start(backend: Backend, plan: &LaunchPlan) -> Self {
        Self::start_by(&PlayerSupervisor::new(backend), plan)
    }

    fn start_by(supervisor: &PlayerSupervisor, plan: &LaunchPlan) -> Self {
        let (sender, reports) = channel();
        let report = move |report| sender.send(report).unwrap();
        let running = supervisor.start(plan, Box::new(report));
        Self { running, reports }
    }

    /// One that runs `script`.
    fn shell(backend: Backend, script: &str) -> Self {
        let player = Self::start(backend, &LaunchPlan::new("sh").args(["-c", script]));
        assert!(matches!(player.next(), Report::Running { .. }));
        player
    }

    fn next(&self) -> Report {
        self.reports.recv_timeout(PATIENCE).unwrap()
    }

    fn end(&self) -> Ended {
        match self.next() {
            Report::Ended(ended) => ended,
            other => panic!("{other:?}"),
        }
    }
}

/// A directory of its own for one test.
struct Folder(PathBuf);

impl Folder {
    fn new(backend: Backend, test: &str) -> Self {
        let id = std::process::id();
        let name = format!("hub-supervisor-{id}-{backend:?}-{test}");
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Waits until there is something in `file`, and returns it.
fn written(file: &Path) -> String {
    let since = Instant::now();
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if text.ends_with('\n') {
            return text.trim().into();
        }
        assert!(since.elapsed() < PATIENCE, "nothing in {}", file.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn is_alive(pid: &str) -> bool {
    let asked = Command::new("kill").args(["-0", pid]).output();
    asked.unwrap().status.success()
}

/// Tries each of these with every backend.
macro_rules! with_both {
    ($($test:ident)*) => {
        mod processes {
            $(#[test] fn $test() { super::$test(super::Backend::Processes); })*
        }
        #[cfg(target_os = "linux")]
        mod systemd {
            $(#[test] fn $test() {
                if crate::systemd::is_there() {
                    super::$test(super::Backend::Best);
                } else {
                    eprintln!("not tried: there is no systemd for this user");
                }
            })*
        }
    };
}

with_both! {
    how_it_ended_is_reported
    one_that_is_not_there_is_not_found
    arguments_arrive_as_they_are
    variables_are_those_of_hub_and_of_the_plan
    it_starts_in_its_folder
    files_are_there_when_it_starts
    it_lasts_as_long_as_what_it_started
    stopping_ends_everything_it_started
    one_that_does_not_want_to_stop_is_ended
    it_goes_on_when_nobody_can_stop_it
    it_can_be_found_again
    scripts_run_around_it
    it_does_not_start_when_the_script_before_fails
    the_script_after_the_end_runs_when_it_is_stopped
    what_it_says_is_reported_before_its_end
    it_is_asked_over_its_input_to_end
    one_that_does_not_listen_is_stopped_all_the_same
    what_is_said_to_it_arrives_in_order
    one_that_does_not_read_much_is_stopped_all_the_same
    it_waits_while_it_is_held
    one_that_is_held_can_be_stopped
}

/// Something that makes a file longer all the time, once that has begun.
fn counting(backend: Backend, out: &Path) -> Player {
    // It ends by itself with the folder, should the test fail.
    let out_path = out.display();
    let count = format!("echo 1 > {out_path}; while echo 1 >> {out_path}; do sleep 0.02; done");
    let player = Player::shell(backend, &count);
    written(out);
    player
}

fn it_waits_while_it_is_held(backend: Backend) {
    let folder = Folder::new(backend, "held");
    let out = folder.file("out");
    let player = counting(backend, &out);
    let length = || std::fs::metadata(&out).unwrap().len();
    player.running.hold(true);
    std::thread::sleep(Duration::from_millis(300));
    let held = length();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(length(), held);
    player.running.hold(false);
    let since = Instant::now();
    while length() == held {
        assert!(
            since.elapsed() < Duration::from_secs(5),
            "it does not go on"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    player.running.stop();
    assert_eq!(player.end(), Ended::Stopped);
}

fn one_that_is_held_can_be_stopped(backend: Backend) {
    let folder = Folder::new(backend, "held-stopped");
    let player = counting(backend, &folder.file("out"));
    player.running.hold(true);
    let asked = Instant::now();
    player.running.stop();
    assert_eq!(player.end(), Ended::Stopped);
    assert!(asked.elapsed() < GRACE, "it did not hear it");
}

fn scripts(before: &str, started: &str, ended: &str) -> Scripts {
    let script = |script: &str| (!script.is_empty()).then(|| script.to_string());
    Scripts {
        before: script(before),
        started: script(started),
        ended: script(ended),
    }
}

fn scripts_run_around_it(backend: Backend) {
    let folder = Folder::new(backend, "scripts");
    let out = folder.file("out");
    // The player waits for the script after the start, which has variables as it has.
    let plan = LaunchPlan::new("sh")
        .args([
            "-c",
            "echo player >> $OUT; until grep -q started $OUT; do sleep 0.05; done; exit 3",
        ])
        .env("OUT", out.display().to_string())
        .scripts(scripts(
            "sleep 0.2; echo before > $OUT",
            "until grep -q player $OUT; do sleep 0.05; done; x=started; echo ${x} >> $OUT; false",
            "sleep 0.3; echo ended >> $OUT",
        ));
    let player = Player::start(backend, &plan);
    assert!(matches!(player.next(), Report::Running { .. }));
    assert_eq!(player.end(), Ended::Exited(3));
    let order = std::fs::read_to_string(out).unwrap();
    assert_eq!(order, "before\nplayer\nstarted\nended\n");
}

fn it_does_not_start_when_the_script_before_fails(backend: Backend) {
    let folder = Folder::new(backend, "failing");
    let out = folder.file("out");
    let plan = LaunchPlan::new("touch").arg(folder.file("started"));
    let ended = format!("echo ended > {}", out.display());
    let player = Player::start(backend, &plan.scripts(scripts("exit 5", "", &ended)));
    let report = player.next();
    assert!(
        matches!(report, Report::Failed(LaunchError::Script)),
        "{report:?}"
    );
    assert_eq!(written(&out), "ended");
    assert!(!folder.file("started").exists());
}

fn the_script_after_the_end_runs_when_it_is_stopped(backend: Backend) {
    let folder = Folder::new(backend, "stopped");
    let (ready, out) = (folder.file("ready"), folder.file("out"));
    let stubborn = format!(
        "trap '' TERM; echo 1 > {}; while :; do sleep 1; done",
        ready.display()
    );
    let ended = format!("echo ended > {}", out.display());
    let plan = LaunchPlan::new("sh").args(["-c", &stubborn]);
    let player = Player::start(backend, &plan.scripts(scripts("", "", &ended)));
    assert!(matches!(player.next(), Report::Running { .. }));
    written(&ready);
    let asked = Instant::now();
    player.running.stop();
    assert_eq!(player.end(), Ended::Stopped);
    assert!(asked.elapsed() >= GRACE);
    assert_eq!(written(&out), "ended");
}

fn how_it_ended_is_reported(backend: Backend) {
    assert_eq!(Player::shell(backend, "exit 0").end(), Ended::Exited(0));
    assert_eq!(Player::shell(backend, "exit 7").end(), Ended::Exited(7));
    assert_eq!(
        Player::shell(backend, "kill -SEGV $$").end(),
        Ended::Crashed(11)
    );
}

fn one_that_is_not_there_is_not_found(backend: Backend) {
    for program in ["no-such-player", "/no/such/player", "/etc/passwd"] {
        let player = Player::start(backend, &LaunchPlan::new(program));
        match player.next() {
            Report::Failed(LaunchError::NotFound(path)) => assert_eq!(path, Path::new(program)),
            other => panic!("{other:?}"),
        }
    }
}

fn arguments_arrive_as_they_are(backend: Backend) {
    let folder = Folder::new(backend, "arguments");
    let args = [
        "$HOME",
        "${HOME}",
        "100%n",
        "a \"b\" 'c'",
        "\\",
        "é",
        "",
        "$$",
    ];
    let out = folder.file("out");
    let plan = LaunchPlan::new("sh")
        .args(["-c", "out=$1; shift; printf '%s|' \"$@\" > \"$out\"", "sh"])
        .arg(&out)
        .args(args);
    let player = Player::start(backend, &plan);
    assert!(matches!(player.next(), Report::Running { .. }));
    assert_eq!(player.end(), Ended::Exited(0));
    let given = std::fs::read_to_string(out).unwrap();
    assert_eq!(given, args.map(|arg| format!("{arg}|")).concat());
}

fn variables_are_those_of_hub_and_of_the_plan(backend: Backend) {
    // Cargo has set this one, for Hub as for everything it runs.
    let hub = std::env::var("CARGO_PKG_NAME").unwrap();
    let script = r#"[ "$PADS" = "$1" ] && [ "$CARGO_PKG_NAME" = "$2" ] && [ "$HOME" = /own ]"#;
    let pads = "03,Pad,a:b0\n04,Pad \"2\" 100% $HOME,a:b1";
    let plan = LaunchPlan::new("sh").args(["-c", script, "sh", pads, &hub]);
    let player = Player::start(backend, &plan.env("PADS", pads).env("HOME", "/own"));
    assert!(matches!(player.next(), Report::Running { .. }));
    assert_eq!(player.end(), Ended::Exited(0));
}

fn it_starts_in_its_folder(backend: Backend) {
    let folder = Folder::new(backend, "working folder");
    let script = "pwd > program";
    let plan = LaunchPlan::new("sh").args(["-c", script]);
    let plan = plan.scripts(scripts("pwd > before", "true", "true"));
    let player = Player::start(backend, &plan.in_folder(&folder.0));
    assert!(matches!(player.next(), Report::Running { .. }));
    assert_eq!(player.end(), Ended::Exited(0));
    let here = format!("{}\n", folder.0.display());
    for name in ["before", "program"] {
        assert_eq!(std::fs::read_to_string(folder.file(name)).unwrap(), here);
    }
}

fn files_are_there_when_it_starts(backend: Backend) {
    let folder = Folder::new(backend, "files");
    let inside = folder.file("new/folder");
    let file = inside.join("settings");
    let plan = LaunchPlan::new("grep").args(["-q", "smooth"]).arg(&file);
    let plan = plan.folder(&inside);
    let player = Player::start(backend, &plan.clone().file(&file, "smooth = true"));
    assert!(matches!(player.next(), Report::Running { .. }));
    assert_eq!(player.end(), Ended::Exited(0));

    let player = Player::start(backend, &plan.file("/no/such/folder/x", ""));
    assert!(matches!(
        player.next(),
        Report::Failed(LaunchError::Spawn(_))
    ));
}

fn it_lasts_as_long_as_what_it_started(backend: Backend) {
    let started = Instant::now();
    let player = Player::shell(backend, "sleep 1 & exit 3");
    assert_eq!(player.end(), Ended::Exited(3));
    assert!(started.elapsed() >= Duration::from_secs(1));
}

fn stopping_ends_everything_it_started(backend: Backend) {
    let folder = Folder::new(backend, "stop");
    let file = folder.file("pid");
    let script = format!("sh -c 'echo $$ > {}; sleep 60' & wait", file.display());
    let player = Player::shell(backend, &script);
    let inner = written(&file);
    assert!(is_alive(&inner));
    player.running.stop();
    player.running.stop();
    assert_eq!(player.end(), Ended::Stopped);
    assert!(!is_alive(&inner));
}

fn one_that_does_not_want_to_stop_is_ended(backend: Backend) {
    let folder = Folder::new(backend, "stubborn");
    let file = folder.file("ready");
    let script = format!(
        "trap '' TERM; echo 1 > {}; while :; do sleep 1; done",
        file.display()
    );
    let player = Player::shell(backend, &script);
    written(&file);
    let asked = Instant::now();
    player.running.stop();
    assert_eq!(player.end(), Ended::Stopped);
    assert!(asked.elapsed() >= GRACE);
}

fn it_goes_on_when_nobody_can_stop_it(backend: Backend) {
    let Player { running, reports } = Player::shell(backend, "sleep 0.5; exit 4");
    drop(running);
    let end = reports.recv_timeout(PATIENCE).unwrap();
    assert!(matches!(end, Report::Ended(Ended::Exited(4))));
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn it_can_be_found_again(backend: Backend) {
    let plan = LaunchPlan::new("sh").args(["-c", "sleep 60 & wait"]);
    let player = Player::start(backend, &plan);
    let Report::Running { ticket } = player.next() else {
        panic!("not running");
    };
    let supervisor = PlayerSupervisor::new(backend);
    let find = || {
        let (sender, reports) = channel();
        let report = move |report| sender.send(report).unwrap();
        let running = supervisor.attach(&ticket, Box::new(report))?;
        Some(Player { running, reports })
    };
    let again = find().unwrap();
    assert!(matches!(again.next(), Report::Running { ticket: same } if same == ticket));
    again.running.stop();
    assert_eq!(again.end(), Ended::Stopped);
    // Whoever started it was not the one to stop it.
    assert_eq!(player.end(), Ended::Crashed(15));
    assert!(find().is_none(), "it is over");
}

#[test]
fn what_is_no_ticket_finds_nothing() {
    let pid = std::process::id();
    let other = [
        String::new(),
        "systemd no-such-unit.service".into(),
        "processes".into(),
        // A process that runs, but is not the one that was meant.
        format!("processes another-boot {pid} 1"),
    ];
    for ticket in other {
        let found = PlayerSupervisor::default().attach(&ticket, Box::new(|_| {}));
        assert!(found.is_none(), "{ticket}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn systemd_is_used_where_it_is_there() {
    if !crate::systemd::is_there() {
        eprintln!("not tried: there is no systemd for this user");
        return;
    }
    let unit = "grep -q app-hub-player- /proc/self/cgroup";
    assert_eq!(Player::shell(Backend::Best, unit).end(), Ended::Exited(0));
    // A daemon is out of the group, but not out of the unit.
    let started = Instant::now();
    let player = Player::shell(Backend::Best, "setsid sleep 1 & exit 0");
    assert_eq!(player.end(), Ended::Exited(0));
    assert!(started.elapsed() >= Duration::from_secs(1));
}

#[cfg(target_os = "linux")]
#[test]
fn hub_knows_its_own_processes() {
    assert!(crate::is_of_hub(std::process::id()));
    assert!(!crate::is_of_hub(1));
    let mut shell = std::process::Command::new("sh");
    let shell = shell.args(["-c", "sleep 5 & echo $!; wait"]);
    let mut shell = shell.stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut said = String::new();
    let output = shell.stdout.take().unwrap();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(output), &mut said).unwrap();
    let inner: u32 = said.trim().parse().unwrap();
    assert!(crate::is_of_hub(shell.id()) && crate::is_of_hub(inner));
    shell.kill().unwrap();
    shell.wait().unwrap();
}

#[test]
fn whose_program_it_is_says_how_it_starts() {
    use Backend::{Best, Processes};
    let way = |backend, in_flatpak| [false, true].map(|own| Way::of(backend, in_flatpak, own));
    assert_eq!(way(Best, false), [Way::Best, Way::Best]);
    assert_eq!(way(Processes, false), [Way::Processes, Way::Processes]);
    for backend in [Best, Processes] {
        assert_eq!(way(backend, true), [Way::Processes, Way::Outside]);
    }
}

/// As if this were in a sandbox, though the system is the same.
#[cfg(target_os = "linux")]
#[test]
fn from_a_flatpak_only_programs_of_the_system_are_units() {
    if !crate::systemd::is_there() {
        eprintln!("not tried: there is no systemd for this user");
        return;
    }
    let supervisor = PlayerSupervisor {
        backend: Backend::Best,
        in_flatpak: true,
    };
    let end = |plan: &LaunchPlan| {
        let player = Player::start_by(&supervisor, plan);
        assert!(matches!(player.next(), Report::Running { .. }));
        player.end()
    };
    let unit = "grep -q app-hub-player- /proc/self/cgroup";
    // Cargo has set this one, for Hub as for everything it runs. `HOME` is from systemd.
    let own = r#"[ "$PADS" = a ] && [ -n "$HOME" ] && [ -z "$CARGO_PKG_NAME" ]"#;
    let script = format!("{unit} && {own}");
    let plan = LaunchPlan::new("/bin/sh").args(["-c", &script]);
    let plan = plan.env("PADS", "a").of_system();
    assert_eq!(end(&plan), Ended::Exited(0));
    let plan = LaunchPlan::new("sh").args(["-c", &format!("! {unit}")]);
    assert_eq!(end(&plan), Ended::Exited(0));

    let program = "/no/such/player";
    let player = Player::start_by(&supervisor, &LaunchPlan::new(program).of_system());
    match player.next() {
        Report::Failed(LaunchError::NotFound(path)) => assert_eq!(path, Path::new(program)),
        other => panic!("{other:?}"),
    }
}

/// One that runs `script` and speaks to Hub.
fn talking(backend: Backend, script: &str) -> Player {
    let plan = LaunchPlan::new("sh").args(["-c", script]).piped("bye");
    Player::start(backend, &plan)
}

impl Player {
    /// What it says until it is over, and how that ended.
    fn said(&self) -> (Vec<String>, Ended) {
        let mut said = Vec::new();
        loop {
            match self.next() {
                Report::Said(line) => said.push(line),
                Report::Running { .. } => {}
                Report::Ended(ended) => return (said, ended),
                Report::Failed(error) => panic!("{error}"),
            }
        }
    }
}

fn what_it_says_is_reported_before_its_end(backend: Backend) {
    // More than fits into a pipe, the last without an end, and something for the log.
    let script = "seq 20000; echo log >&2; printf 'Một \\377'; exit 4";
    let (said, ended) = talking(backend, script).said();
    assert_eq!(ended, Ended::Exited(4));
    let odd: Vec<_> = said
        .iter()
        .filter(|line| line.parse::<u32>().is_err())
        .collect();
    assert_eq!(odd, ["Một \u{fffd}"]);
    assert_eq!(said.len(), 20001);
    assert_eq!(said[19999], "20000");
    assert_eq!(said[20000], "Một \u{fffd}");
}

fn it_is_asked_over_its_input_to_end(backend: Backend) {
    let script = "trap 'echo signal' TERM; echo hello; read line; echo $line; exit 0";
    let player = talking(backend, script);
    let mut hello = false;
    while !hello {
        hello = matches!(player.next(), Report::Said(line) if line == "hello");
    }
    player.running.stop();
    player.running.stop();
    assert_eq!(player.said(), (vec!["bye".into()], Ended::Stopped));
}

fn one_that_does_not_listen_is_stopped_all_the_same(backend: Backend) {
    let player = talking(backend, "exec sleep 60");
    assert!(matches!(player.next(), Report::Running { .. }));
    let since = Instant::now();
    player.running.stop();
    assert_eq!(player.said(), (vec![], Ended::Stopped));
    assert!(since.elapsed() >= pipe::QUIT_WITHIN);
    assert!(since.elapsed() < GRACE);
}

fn what_is_said_to_it_arrives_in_order(backend: Backend) {
    let script = "sleep 0.2; while read -r line; do echo ${#line}; [ $line = bye ] && exit; done";
    let player = talking(backend, script);
    // Said before it runs, and much more than fits into a pipe.
    player.running.say("one".into());
    player.running.say("x".repeat(300_000));
    assert!(matches!(player.next(), Report::Running { .. }));
    player.running.say("third".into());
    player.running.stop();
    player.running.say("too late".into());
    let expected = ["3", "300000", "5", "3"].map(String::from).to_vec();
    assert_eq!(player.said(), (expected, Ended::Stopped));
}

fn one_that_does_not_read_much_is_stopped_all_the_same(backend: Backend) {
    let player = talking(backend, "exec sleep 60");
    player.running.say("x".repeat(2_000_000));
    assert!(matches!(player.next(), Report::Running { .. }));
    let since = Instant::now();
    player.running.stop();
    assert_eq!(player.said(), (vec![], Ended::Stopped));
    assert!(since.elapsed() < GRACE);
}
