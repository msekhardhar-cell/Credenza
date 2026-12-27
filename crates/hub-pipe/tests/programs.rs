//! The side of a program, tried with a real one: this program starts itself.

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("program") => unix::program(),
        Some("talker") => unix::talker(),
        _ => {
            unix::only_messages_are_in_the_pipe();
            unix::a_program_goes_on_without_hub();
            unix::a_hub_that_hangs_is_not_waited_for();
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use hub_pipe::comic::{Progress, Said};
    use hub_pipe::{Heard, Pipe};

    fn progress(page: u32) -> Said {
        Said::Progress(Progress {
            path: "/c/Một\n1.cbz".into(),
            page,
            pages: 9,
            finished: false,
            time: 5,
        })
    }

    /// Says something between other output, and ends when it is told to. It says back what it
    /// hears.
    pub fn program() {
        let mut pipe = Pipe::open().unwrap();
        println!("a library says something");
        // It has the input and output of this one.
        let mut child = Command::new("sh");
        child.args(["-c", "echo so does a child; cat; sleep 3 &"]);
        assert!(child.status().unwrap().success());
        pipe.say(&progress(1));
        // What Hub says before that is not lost.
        std::thread::sleep(Duration::from_millis(200));
        let (sender, heard) = channel();
        pipe.listen(move |heard| sender.send(heard).unwrap())
            .unwrap();
        let end = loop {
            match heard.recv_timeout(Duration::from_secs(20)).unwrap() {
                Heard::<Said>::Asked(said) => pipe.say(&said),
                end => break end,
            }
        };
        drop(pipe);
        eprintln!("ended: {end:?}");
    }

    /// Says more than fits into a pipe.
    pub fn talker() {
        let pipe = Pipe::open().unwrap();
        for page in 0..10_000 {
            pipe.say(&progress(page));
        }
        let since = Instant::now();
        drop(pipe);
        eprintln!("waited: {}", since.elapsed().as_secs());
    }

    fn start(what: &str) -> Child {
        let mut command = Command::new(std::env::current_exe().unwrap());
        let command = command.arg(what).stdin(Stdio::piped());
        let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    }

    /// What `child` wrote as its log. Not to the end, which what it started may have, too.
    fn log(child: &mut Child, until: &str) -> String {
        let mut text = String::new();
        for line in BufReader::new(child.stderr.take().unwrap()).lines() {
            let line = line.unwrap();
            text += &format!("{line}\n");
            if line.contains(until) {
                break;
            }
        }
        text
    }

    pub fn only_messages_are_in_the_pipe() {
        let mut child = start("program");
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let ready = r#"{"jsonrpc":"2.0","method":"ready","params":{"protocol":1}}"#;
        assert_eq!(line.trim_end(), ready);
        line.clear();
        output.read_line(&mut line).unwrap();
        assert_eq!(hub_pipe::read(line.trim_end()), Some(progress(1)));
        let two = hub_pipe::line(&progress(2)).unwrap();
        let quit = format!("nonsense\n{two}\n{}\n", hub_pipe::quit());
        let mut input = child.stdin.take().unwrap();
        input.write_all(quit.as_bytes()).unwrap();
        // The end is there although something the program started still runs.
        let mut rest = String::new();
        output.read_to_string(&mut rest).unwrap();
        assert_eq!(hub_pipe::read(rest.trim_end()), Some(progress(2)));
        let log = log(&mut child, "ended");
        for says in ["a library says", "so does a child", "ended: Quit"] {
            assert!(log.contains(says), "{log}");
        }
        assert!(child.wait().unwrap().success());
    }

    pub fn a_program_goes_on_without_hub() {
        let mut child = start("program");
        drop((child.stdin.take(), child.stdout.take()));
        let log = log(&mut child, "ended");
        assert!(log.contains("ended: Gone"), "{log}");
        assert!(child.wait().unwrap().success());
    }

    pub fn a_hub_that_hangs_is_not_waited_for() {
        let mut child = start("talker");
        let log = log(&mut child, "waited");
        assert!(log.contains("waited: 1"), "{log}");
        assert!(child.wait().unwrap().success());
    }
}
