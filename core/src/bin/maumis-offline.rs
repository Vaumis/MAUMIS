//! Offline deterministic protocol demonstration, not an AI model adapter.
use maumis_core::{message::{Envelope, Kind}, semantic::{Budget, Payload}, typed, typed_gateway::TypedGateway, transport::{read_frame, write_frame}, session::State};
use std::{error::Error, io::{self, Write}, process::{Command, Stdio}};
fn worker() -> Result<(), Box<dyn Error>> {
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
    let mut stdout = io::stdout().lock();
    write_frame(&mut stdout, &reply)?;
    stdout.flush()?;
    Ok(())
}
fn host() -> Result<(), Box<dyn Error>> {
    let mut gateway = TypedGateway::default();
    gateway.grant("host".into(),"worker".into(),1)?;
    let task = Envelope { version: 1, id: "task-1".into(), sender: "host".into(), recipient: "worker".into(),
        correlation: None, kind: Kind::Task, payload: typed::encode(&Payload::Task {
            objective: "check offline transport".into(), constraints: vec!["no external calls".into()],
            budget: Budget { max_tokens: 32, max_millis: 1000 }
        })? };
    gateway.accept("host",&task)?;
    let mut child = Command::new(std::env::current_exe()?).arg("--worker")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let result = (|| -> Result<Payload, Box<dyn Error>> {
        let mut input = child.stdin.take().ok_or("missing child stdin")?;
        write_frame(&mut input, &task)?;
        input.flush()?;
        drop(input);
        let mut output = child.stdout.take().ok_or("missing child stdout")?;
        let reply = read_frame(&mut output)?.ok_or("missing reply")?;
        if reply.kind != Kind::Result || reply.correlation.as_deref() != Some(task.id.as_str()) {
            return Err("unexpected reply".into());
        }
        let payload = gateway.accept("worker", &reply)?;
        if read_frame(&mut output)?.is_some() { return Err("unexpected extra frame".into()); }
        Ok(payload)
    })();
    if result.is_err() { let _ = child.kill(); }
    let status = child.wait()?;
    let payload = result?;
    if !status.success() || gateway.state(&task.id) != Some(State::Completed) {
        return Err("offline exchange incomplete".into());
    }
    let Payload::Result { summary, .. } = payload else { return Err("unexpected reply payload".into()); };
    println!("{summary}");
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        None => host(),
        Some("--worker") => worker(),
        _ => Err("unsupported argument".into()),
    }
}
