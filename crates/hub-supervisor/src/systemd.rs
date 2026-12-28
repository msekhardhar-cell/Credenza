//! Players as units of the user's systemd, which knows every process of one, even a daemon.
//!
//! systemd starts the player, not Hub. So it goes on whatever becomes of Hub, and gets
//! Hub's environment from here, as that of systemd may know nothing of the desktop. Only from
//! within a sandbox it does not, as nothing there says how it is outside (ADR-0072).

use std::ffi::OsString;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hub_traits::{Ended, LaunchError, LaunchPlan, Report, Reporter};
use zbus::blocking::{Connection, MessageIterator, Proxy, connection, fdo::PropertiesProxy};
use zbus::names::InterfaceName;
use zbus::zvariant::{Array, Fd, OwnedObjectPath, Value};
use zbus::{MatchRule, message};

use crate::pipe::{self, Ends, QUIT_WITHIN, Talk};
use crate::scripts::SHELL;
use crate::{Event, GRACE, Way};

const SERVICE: &str = "org.freedesktop.systemd1";
const MANAGER: &str = "/org/freedesktop/systemd1";
const MANAGER_INTERFACE: &str = "org.freedesktop.systemd1.Manager";
const UNIT_INTERFACE: &str = "org.freedesktop.systemd1.Unit";
const SERVICE_INTERFACE: &str = "org.freedesktop.systemd1.Service";

/// What tells tickets of this kind from others.
const KIND: &str = "systemd";

/// How long to wait for an answer of systemd.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// How long the script after the end may take, such as one that copies saves somewhere.
const SCRIPT_WITHIN: Duration = Duration::from_secs(10 * 60);

/// The signal that ends a process whatever it wants.
const SIGKILL: i32 = 9;

/// What systemd itself exits with in place of a program that it cannot start.
const NOT_STARTED: std::ops::RangeInclusive<i32> = 200..=243;

/// The one of these that says that there is no such program, or none that can run.
const NO_PROGRAM: i32 = 203;

/// Variables that say something about the process that has them.
const OF_ONE_PROCESS: [&str; 5] = [
    "INVOCATION_ID",
    "JOURNAL_STREAM",
    "MANAGERPID",
    "NOTIFY_SOCKET",
    "SYSTEMD_EXEC_PID",
];

/// Why a player has to be started some other way. Nothing was started.
#[derive(Debug)]
pub(crate) struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Runs `program` as `plan` says until it and everything it has started is over.
pub(crate) fn run(
    program: &Path,
    plan: &LaunchPlan,
    way: Way,
    (events, sender): (&Receiver<Event>, &Sender<Event>),
    report: &Reporter,
) -> Result<(), Refused> {
    let refused = |error: &dyn std::fmt::Display| Refused(error.to_string());
    let connection = connect().map_err(|error| refused(&error))?;
    let manager = manager(&connection).map_err(|error| refused(&error))?;
    let command =
        command(program, plan.args_slice()).ok_or_else(|| refused(&"a name is not UTF-8"))?;
    // Without this it does not say when something changes.
    let subscribed = manager.call::<_, _, ()>("Subscribe", &());
    subscribed.map_err(|error| refused(&error))?;

    let name = unit_name();
    // An array would be sent as something else than a list.
    let nothing: Vec<(&str, Vec<(&str, Value<'_>)>)> = Vec::new();
    let (talk, ends) = pipe::open(plan, sender).map_err(|error| refused(&error))?;
    let mut properties = properties(program, command, plan, way);
    properties.extend(ends.into_iter().flat_map(streams));
    let start = (&name, "fail", properties, nothing);
    let started = manager.call::<_, _, OwnedObjectPath>("StartTransientUnit", &start);
    // With the ends of the player, which are to be closed with that.
    drop(start);
    match started {
        Ok(_) => {}
        Err(error @ zbus::Error::MethodError(..)) => return Err(refused(&error)),
        Err(error) => {
            // It may be running all the same, so it must not be started a second time.
            report(Report::Failed(LaunchError::Spawn(error.to_string())));
            return Ok(());
        }
    }
    tracing::info!(unit = name, "player started");
    let unit = Unit {
        connection,
        manager,
        name,
        unseen: (way == Way::Outside).then(|| program.into()),
    };
    unit.run((events, sender), talk, report);
    Ok(())
}

fn connect() -> zbus::Result<Connection> {
    let session = connection::Builder::session()?;
    session.method_timeout(ANSWER_WITHIN).build()
}

fn manager(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(connection, SERVICE, MANAGER, MANAGER_INTERFACE)
}

/// A player that systemd runs. Its unit is kept, once it has ended, for as long as the
/// connection is open.
pub(crate) struct Unit {
    connection: Connection,
    manager: Proxy<'static>,
    name: String,
    /// Its program, if nobody has looked yet whether that is there.
    unseen: Option<PathBuf>,
}

impl Unit {
    /// The one with this ticket, if it still runs.
    pub(crate) fn find(ticket: &str) -> Option<Self> {
        let name = ticket.strip_prefix(KIND)?.trim_start().to_string();
        let find = || {
            let connection = connect()?;
            let manager = manager(&connection)?;
            manager.call::<_, _, ()>("Subscribe", &())?;
            // Systemd forgets a unit that is over, unless somebody has asked it not to.
            manager.call::<_, _, ()>("RefUnit", &name)?;
            Ok((connection, manager))
        };
        let found: zbus::Result<_> = find();
        let (connection, manager) = found
            .inspect_err(|error| tracing::info!(unit = name, %error, "the player is gone"))
            .ok()?;
        Some(Self {
            connection,
            manager,
            name,
            unseen: None,
        })
    }

    /// Reports what becomes of it, until it is over or cannot be followed.
    pub(crate) fn run(
        &self,
        (events, sender): (&Receiver<Event>, &Sender<Event>),
        mut talk: Talk,
        report: &Reporter,
    ) {
        if let Err(error) = self.follow((events, sender), &mut talk, report) {
            tracing::error!(%error, "cannot follow the player");
            report(Report::Ended(Ended::Unknown));
        }
    }

    fn ticket(&self) -> String {
        format!("{KIND} {}", self.name)
    }

    /// Does what [`run`](Self::run) says, as long as systemd answers.
    fn follow(
        &self,
        (events, sender): (&Receiver<Event>, &Sender<Event>),
        talk: &mut Talk,
        report: &Reporter,
    ) -> zbus::Result<()> {
        let path: OwnedObjectPath = self.manager.call("GetUnit", &self.name)?;
        let changes = MatchRule::builder()
            .msg_type(message::Type::Signal)
            .sender(SERVICE)?
            .path(&path)?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .build();
        let changes = MessageIterator::for_match_rule(changes, &self.connection, None)?;
        let sender = sender.clone();
        // Ends with the connection.
        let forwarding = move || {
            for _ in changes {
                if sender.send(Event::Changed).is_err() {
                    return;
                }
            }
            let _ = sender.send(Event::Changed);
        };
        let thread = std::thread::Builder::new().name("player-changes".into());
        thread
            .spawn(forwarding)
            .map_err(|error| zbus::Error::Failure(error.to_string()))?;
        let ended = self.watch(&path, (events, talk), report);
        let _ = self.connection.clone().close();
        let ended = ended?;
        talk.finish(events, report);
        report(ended);
        Ok(())
    }

    /// Has systemd stop it. Returns when that was.
    fn stop(&self) -> zbus::Result<Instant> {
        // One that is held would not hear it. To stop it is worth trying all the same.
        if let Err(error) = self.hold(false) {
            tracing::debug!(%error, "cannot let the player go on before it is stopped");
        }
        let stop = (&self.name, "replace");
        let _: OwnedObjectPath = self.manager.call("StopUnit", &stop)?;
        Ok(Instant::now())
    }

    /// Has systemd hold it where it is, or let it go on.
    fn hold(&self, held: bool) -> zbus::Result<()> {
        let method = if held { "FreezeUnit" } else { "ThawUnit" };
        self.manager.call(method, &self.name)
    }

    /// Waits until it is over, and stops it when `events` say so. Returns what to report
    /// then.
    fn watch(
        &self,
        path: &OwnedObjectPath,
        (events, talk): (&Receiver<Event>, &mut Talk),
        report: &Reporter,
    ) -> zbus::Result<Report> {
        let properties = PropertiesProxy::new(&self.connection, SERVICE, path)?;
        let mut runs = false;
        // When it was asked over its input, and when systemd was asked to stop it.
        let mut asked: Option<Instant> = None;
        let mut stopped: Option<Instant> = None;
        loop {
            // Read after asking to be told of changes, so none is missed. The code comes first:
            // one that is there by now belongs to the state, or to one before it.
            let code: i32 = property(&properties, SERVICE_INTERFACE, "ExecMainCode")?;
            let status: i32 = property(&properties, SERVICE_INTERFACE, "ExecMainStatus")?;
            let since: u64 = property(&properties, SERVICE_INTERFACE, "ExecMainStartTimestamp")?;
            let is_refused = code != 0 && NOT_STARTED.contains(&status);
            let began = since != 0 && !is_refused;
            let state: String = property(&properties, UNIT_INTERFACE, "ActiveState")?;
            let step: String = property(&properties, UNIT_INTERFACE, "SubState")?;
            // It is also inactive before its turn to be started has come.
            let waits = state == "inactive" && code == 0 && !runs && stopped.is_none();
            if matches!(state.as_str(), "inactive" | "failed") && !waits {
                let code = property(&properties, SERVICE_INTERFACE, "ExecMainCode")?;
                let status = property(&properties, SERVICE_INTERFACE, "ExecMainStatus")?;
                // It may have started and ended since these were read.
                let since: u64 =
                    property(&properties, SERVICE_INTERFACE, "ExecMainStartTimestamp")?;
                let ended = ended(code, status);
                if stopped.or(asked).is_some() {
                    return Ok(Report::Ended(Ended::Stopped));
                }
                let result: String = property(&properties, SERVICE_INTERFACE, "Result")?;
                // Something ended badly, but the program was never there.
                let is_script =
                    matches!(&*result, "exit-code" | "signal" | "core-dump" | "timeout");
                if !runs && since == 0 && is_script {
                    return Ok(Report::Failed(LaunchError::Script));
                }
                if let (false, Ended::Exited(status)) = (runs, ended)
                    && NOT_STARTED.contains(&status)
                {
                    if let (NO_PROGRAM, Some(program)) = (status, &self.unseen) {
                        let error = LaunchError::NotFound(program.clone());
                        return Ok(Report::Failed(error));
                    }
                    let error = format!("systemd cannot run it ({status})");
                    return Ok(Report::Failed(LaunchError::Spawn(error)));
                }
                if !runs {
                    report(Report::Running {
                        ticket: self.ticket(),
                    });
                }
                return Ok(Report::Ended(ended));
            }
            // It is "activating" until the program has taken the place of systemd's process, and
            // while the script after the start runs. That after the end runs also if the program
            // was never there.
            let has_started = began && (state != "activating" || step == "start-post");
            if !waits && has_started && !runs {
                runs = true;
                report(Report::Running {
                    ticket: self.ticket(),
                });
            }
            let event = loop {
                let left = |since: Instant, all: Duration| all.saturating_sub(since.elapsed());
                let event = match (asked, stopped) {
                    // systemd gives it as long as the script after the end, which is too long here.
                    (_, Some(since)) if step == "stop-sigterm" => {
                        events.recv_timeout(left(since, GRACE))
                    }
                    (Some(since), None) => events.recv_timeout(left(since, QUIT_WITHIN)),
                    _ => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                // These do not make it something else to systemd.
                match event {
                    Ok(Event::Said(line)) => report(Report::Said(line)),
                    Ok(Event::Say(line)) => talk.say(line),
                    Ok(Event::Silent) => talk.silent(),
                    Ok(Event::Hold(held)) => {
                        if let Err(error) = self.hold(held) {
                            tracing::warn!(%error, held, "cannot hold the player or let it go on");
                        }
                    }
                    event => break event,
                }
            };
            match event {
                // Taken out above.
                Ok(
                    Event::Changed
                    | Event::Say(_)
                    | Event::Said(_)
                    | Event::Silent
                    | Event::Hold(_),
                ) => {}
                Ok(Event::Stop) if asked.or(stopped).is_some() => {}
                Ok(Event::Stop) if talk.quit() => asked = Some(Instant::now()),
                Ok(Event::Stop) => stopped = Some(self.stop()?),
                Err(RecvTimeoutError::Timeout) if stopped.is_none() => {
                    stopped = Some(self.stop()?);
                }
                Err(RecvTimeoutError::Timeout) => {
                    let kill = (&self.name, "all", SIGKILL);
                    self.manager.call::<_, _, ()>("KillUnit", &kill)?;
                    // It does not take long now, and is not asked for again at once.
                    stopped = Some(Instant::now());
                }
                // Not while `follow` has a sender.
                Err(RecvTimeoutError::Disconnected) => return Ok(Report::Ended(Ended::Unknown)),
            }
        }
    }
}

fn property<T>(properties: &PropertiesProxy<'_>, interface: &str, name: &str) -> zbus::Result<T>
where
    T: TryFrom<zbus::zvariant::OwnedValue>,
    T::Error: Into<zbus::Error>,
{
    let value = properties.get(InterfaceName::try_from(interface)?, name)?;
    T::try_from(value).map_err(Into::into)
}

/// What systemd says about the first process: how it ended, as `waitid` puts it, and with
/// which code or signal.
fn ended(code: i32, status: i32) -> Ended {
    match code {
        1 => Ended::Exited(status),
        2 | 3 => Ended::Crashed(status),
        _ => Ended::Unknown,
    }
}

/// A name that no other unit has.
fn unit_name() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_nanos();
    format!("app-hub-player-{}-{now}.service", std::process::id())
}

/// What `program` is started with, itself first, or `None` if D-Bus cannot carry it.
fn command(program: &Path, args: &[OsString]) -> Option<Vec<String>> {
    let args = args.iter().map(|arg| arg.to_str());
    let words = std::iter::once(program.to_str()).chain(args);
    // systemd puts variables in, unless told otherwise.
    words
        .map(|word| word.map(|word| word.replace('$', "$$")))
        .collect()
}

/// Gives the player its `ends` of the pipe.
fn streams(ends: Ends) -> [(&'static str, Value<'static>); 4] {
    let value = |end: OwnedFd| Value::from(Fd::from(end));
    [
        ("StandardInputFileDescriptor", value(ends.input.into())),
        ("StandardOutputFileDescriptor", value(ends.output.into())),
        // The log is not for the pipe. Systemd puts both in one place if they are called the
        // same, and usually they are, although the output is the end above.
        ("StandardOutput", Value::from("null")),
        ("StandardError", Value::from("journal")),
    ]
}

fn properties(
    program: &Path,
    command: Vec<String>,
    plan: &LaunchPlan,
    way: Way,
) -> Vec<(&'static str, Value<'static>)> {
    let program = program.to_string_lossy().into_owned();
    let start = Array::from(vec![(program, command, false)]);
    let own = plan.env_slice();
    let scripts = plan.own_scripts();
    // systemd refuses two with one name.
    let is_other = |(name, _): &(OsString, OsString)| own.iter().all(|(other, _)| name != &**other);
    // Outside, systemd has those of the desktop, and Hub's are about its sandbox.
    let is_with_hub = way != Way::Outside;
    let hub = is_with_hub.then(std::env::vars_os).into_iter().flatten();
    let hub = hub.filter(is_other);
    let own = own.iter().map(|(name, value)| (name.into(), value.into()));
    let variables = environment(hub.chain(own));
    let mut properties = vec![
        ("Description", Value::from("A player started by Credenza")),
        // Says whether the program could be started at all.
        ("Type", Value::from("exec")),
        // Some programs go on in a process other than their first.
        ("ExitType", Value::from("cgroup")),
        ("ExecStart", Value::from(start)),
        ("Environment", Value::from(variables)),
        // A script may wait for something, and the player can be stopped meanwhile.
        ("TimeoutStartUSec", Value::from(u64::MAX)),
        (
            "TimeoutStopUSec",
            Value::from(match &scripts.ended {
                Some(_) => micros(SCRIPT_WITHIN),
                None => micros(GRACE),
            }),
        ),
        // Kept until it was read how it ended, but no longer.
        ("CollectMode", Value::from("inactive-or-failed")),
        ("AddRef", Value::from(true)),
    ];
    let around = [
        ("ExecStartPre", &scripts.before, false),
        ("ExecStartPost", &scripts.started, true),
        ("ExecStopPost", &scripts.ended, true),
    ];
    for (property, script, may_fail) in around {
        if let Some(script) = script {
            let [shell, option] = SHELL.map(String::from);
            let words = vec![shell.clone(), option, script.replace('$', "$$")];
            let run = Array::from(vec![(shell, words, may_fail)]);
            properties.push((property, Value::from(run)));
        }
    }
    let of_hub = || std::env::current_dir().ok().filter(|_| is_with_hub);
    let folder = plan.working_folder().map(Path::to_path_buf).or_else(of_hub);
    if let Some(folder) = folder.and_then(|folder| folder.into_os_string().into_string().ok()) {
        properties.push(("WorkingDirectory", Value::from(folder)));
    }
    properties
}

fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// Those of `variables` that a player needs and systemd takes: one that it does not would
/// have it refuse them all.
fn environment(variables: impl Iterator<Item = (OsString, OsString)>) -> Vec<String> {
    let valid = |(name, value): (OsString, OsString)| {
        let (name, value) = (name.into_string().ok()?, value.into_string().ok()?);
        let named = name
            .chars()
            .all(|char| char == '_' || char.is_ascii_alphanumeric());
        let named = named && !name.starts_with(|char: char| char.is_ascii_digit());
        let is_text = |char: char| !char.is_control() || matches!(char, '\t' | '\n');
        let valid = named && !name.is_empty() && value.chars().all(is_text);
        (valid && !OF_ONE_PROCESS.contains(&name.as_str())).then(|| format!("{name}={value}"))
    };
    variables.filter_map(valid).collect()
}

/// Whether there is a systemd to ask.
#[cfg(test)]
pub(crate) fn is_there() -> bool {
    let version = connect().and_then(|connection| {
        let manager = manager(&connection)?;
        manager.get_property::<String>("Version")
    });
    version.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_variables_that_systemd_takes_are_passed_on() {
        let variables = [
            ("DISPLAY", ":0"),
            ("BASH_FUNC_which%%", "() { :; }"),
            ("1ST", "x"),
            ("LINES_", "a\nb"),
            ("BELL", "\u{7}"),
            ("NOTIFY_SOCKET", "/run/x"),
            ("EMPTY", ""),
        ];
        let variables = variables.map(|(name, value)| (name.into(), value.into()));
        let passed = environment(variables.into_iter());
        assert_eq!(passed, ["DISPLAY=:0", "LINES_=a\nb", "EMPTY="]);
    }
}
