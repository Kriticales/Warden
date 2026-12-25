//! Warden: run the Java processes of an installation with a time limit.

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};


/// Run the command to its end and return its output, like [`Command::output`], but kill it
/// and return none if it's still running, or holding its output, after the given limit. The 
/// environment variables that change the options of any Java are removed.
pub fn output_with_limit(command: &mut Command, limit: Duration) -> io::Result<Option<Output>> {

    let deadline = Instant::now() + limit;

    // The user's options would win over the ones of the command, a memory limit for example.
    for name in ["_JAVA_OPTIONS", "JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS"] {
        command.env_remove(name);
    }

    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let res = wait_output(&mut child, deadline);
    if !matches!(res, Ok(Some(_))) {
        // The original result matters more, and killing an already exited process is fine.
        let _ = child.kill();
        let _ = child.wait();
    }

    res

}

/// Read both outputs and wait for the exit, returning none past the deadline.
fn wait_output(child: &mut Child, deadline: Instant) -> io::Result<Option<Output>> {

    // Both are read at the same time because the process blocks when a pipe is full.
    let stdout = read_in_background(child.stdout.take())?;
    let stderr = read_in_background(child.stderr.take())?;

    let Some(stdout) = receive(&stdout, deadline)? else { return Ok(None) };
    let Some(stderr) = receive(&stderr, deadline)? else { return Ok(None) };

    // The process usually exits as soon as its outputs are closed.
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(Output { status, stdout, stderr }));
        } else if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }

}

/// Read the pipe to its end in another thread. It's not joined past the deadline: a child of 
/// the killed process may still hold the pipe, the thread then ends with it.
fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> io::Result<Receiver<io::Result<Vec<u8>>>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new().spawn(move || {
        let mut buf = Vec::new();
        let res = match pipe {
            Some(mut pipe) => pipe.read_to_end(&mut buf).map(|_| buf),
            None => Ok(buf),
        };
        let _ = tx.send(res);
    })?;
    Ok(rx)
}

fn receive(rx: &Receiver<io::Result<Vec<u8>>>, deadline: Instant) -> io::Result<Option<Vec<u8>>> {
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(res) => res.map(Some),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("output reader stopped")),
    }
}
