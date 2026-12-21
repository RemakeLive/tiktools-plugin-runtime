//! Local conformance driver; forwards browser test events through the loader.
use serde_json::Value;
use std::{
    fs,
    io::{self, BufRead, Write},
    path::PathBuf,
};
use tiktools_plugin_loader::host_view::HostViewSession;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let worker = PathBuf::from(args.next().ok_or("pass the worker executable")?);
    let source = fs::read_to_string(args.next().ok_or("pass the fixture source")?)?;
    let (mut session, initial) = HostViewSession::start(&worker, &source).await?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{initial}")?;
    stdout.flush()?;
    for line in io::stdin().lock().lines() {
        let event: Value = serde_json::from_str(&line?)?;
        let view = session.event(event).await?;
        writeln!(stdout, "{view}")?;
        stdout.flush()?;
    }
    session.close().await?;
    Ok(())
}
