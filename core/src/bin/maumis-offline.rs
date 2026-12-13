//! Offline deterministic protocol demonstration, not an AI model adapter.
use maumis_core::{message::{Envelope, Kind}, semantic::{Budget, Payload}, typed, typed_gateway::TypedGateway, transport::{read_frame, write_frame}, session::State};
use std::{error::Error, io::{self, Write}, process::{Child, Command, Stdio}, sync::mpsc, thread, time::{Duration, Instant}};

const STALL: Duration = Duration::from_secs(60);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault { None, BeforeReply, AfterReply, ExtraReply, FailedExit }

fn worker(fault: Fault) -> Result<(), Box<dyn Error>> {
    let task = read_frame(&mut io::stdin().lock())?.ok_or("missing task")?;
    if task.sender != "host" || task.recipient != "worker" || task.kind != Kind::Task || task.correlation.is_some() {
        return Err("unexpected task route".into());
    }
    let payload = typed::validate_envelope(&task)?;
    let Payload::Task { objective, .. } = payload else { return Err("expected task".into()); };
    // A fixed demonstration handler: no model calls, tools, or execution of incoming text.
    if objective != "check offline transport" { return Err("unsupported demonstration task".into()); }
    let reply = Envelope { version: 1, id: "result-1".into(), sender: "worker".into(), recipient: "host".into(),
        correlation: Some(task.id), kind: Kind::Result, payload: typed::encode(&Payload::Result {
            summary: "offline transport received".into(), evidence: vec!["local-demo".into()]
        })? };
    if fault == Fault::BeforeReply { thread::sleep(STALL); }
    let mut stdout = io::stdout().lock();
    write_frame(&mut stdout, &reply)?;
    stdout.flush()?;
    if fault == Fault::AfterReply { thread::sleep(STALL); }
    if fault == Fault::ExtraReply { write_frame(&mut stdout, &reply)?; stdout.flush()?; }
    if fault == Fault::FailedExit { return Err("injected worker failure".into()); }
    Ok(())
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// Only supervise our own fixed executable, not arbitrary commands or process trees.
fn stop_child(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        if let Err(error) = child.kill() {
            // The child may have exited between try_wait and kill.
            if child.try_wait()?.is_none() { return Err(error); }
        }
        child.wait()?;
    }
    Ok(())
}

fn supervise(task: Envelope, worker_arg: &str, timeout: Duration) -> io::Result<Envelope> {
    let start = Instant::now();
    let mut child = Command::new(std::env::current_exe()?).arg(worker_arg)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let result = (|| -> io::Result<Envelope> {
        let mut input = child.stdin.take().ok_or_else(|| invalid("missing child stdin"))?;
        let mut output = child.stdout.take().ok_or_else(|| invalid("missing child stdout"))?;
        let (tx, rx) = mpsc::sync_channel(1);
        // Blocking pipe I/O never holds the child handle or blocks the supervisor.
        thread::Builder::new().name("maumis-demo-io".into()).spawn(move || {
            let exchange = (|| -> io::Result<Envelope> {
                write_frame(&mut input, &task)?;
                input.flush()?;
                drop(input);
                let reply = read_frame(&mut output)?.ok_or_else(|| invalid("missing reply"))?;
                if read_frame(&mut output)?.is_some() {
                    return Err(invalid("unexpected extra frame"));
                }
                Ok(reply)
            })();
            let _ = tx.send(exchange);
        })?;
        let mut reply = None;
        loop {
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "offline exchange deadline exceeded"));
            }
            if reply.is_none() {
                match rx.try_recv() {
                    Ok(value) => reply = Some(value?),
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => return Err(invalid("I/O thread disconnected")),
                }
            }
            if let Some(status) = child.try_wait()? {
                if !status.success() { return Err(invalid("worker exited unsuccessfully")); }
                if let Some(value) = reply.take() {
                    if start.elapsed() >= timeout {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "offline exchange deadline exceeded"));
                    }
                    return Ok(value);
                }
            }
            thread::sleep(remaining.min(Duration::from_millis(5)));
        }
    })();
    if result.is_err() { stop_child(&mut child)?; }
    result
}

fn host(fault: Fault) -> Result<(), Box<dyn Error>> {
    let mut gateway = TypedGateway::default();
    gateway.grant("host".into(),"worker".into(),1)?;
    let max_millis = if matches!(fault, Fault::BeforeReply | Fault::AfterReply) { 1000 } else { 5000 };
    let task = Envelope { version: 1, id: "task-1".into(), sender: "host".into(), recipient: "worker".into(),
        correlation: None, kind: Kind::Task, payload: typed::encode(&Payload::Task {
            objective: "check offline transport".into(), constraints: vec!["no external calls".into()],
            budget: Budget { max_tokens: 32, max_millis }
        })? };
    let Payload::Task { budget, .. } = gateway.accept("host", &task)? else {
        return Err("unexpected admitted payload".into());
    };
    let task_id = task.id.clone();
    let worker_arg = match fault {
        Fault::None => "--worker",
        Fault::BeforeReply => "--worker-stall-before",
        Fault::AfterReply => "--worker-stall-after",
        Fault::ExtraReply => "--worker-extra",
        Fault::FailedExit => "--worker-failed-exit",
    };
    // Commit the result only after a bounded exchange, exactly one frame, EOF,
    // and successful exit. A late or incomplete exchange never completes the task.
    let reply = supervise(task, worker_arg, Duration::from_millis(budget.max_millis))?;
    if reply.kind != Kind::Result || reply.correlation.as_deref() != Some(task_id.as_str()) {
        return Err("unexpected reply".into());
    }
    let payload = gateway.accept("worker", &reply)?;
    if gateway.state(&task_id) != Some(State::Completed) { return Err("offline exchange incomplete".into()); }
    let Payload::Result { summary, .. } = payload else { return Err("unexpected reply payload".into()); };
    println!("{summary}");
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        None => host(Fault::None),
        Some("--worker") => worker(Fault::None),
        Some("--worker-stall-before") => worker(Fault::BeforeReply),
        Some("--worker-stall-after") => worker(Fault::AfterReply),
        Some("--worker-extra") => worker(Fault::ExtraReply),
        Some("--worker-failed-exit") => worker(Fault::FailedExit),
        Some("--test-stall-before") => host(Fault::BeforeReply),
        Some("--test-stall-after") => host(Fault::AfterReply),
        Some("--test-extra") => host(Fault::ExtraReply),
        Some("--test-failed-exit") => host(Fault::FailedExit),
        _ => Err("unsupported argument".into()),
    }
}
