//! Conformance driver for the separate rquickjs view-worker binary.
use serde_json::json;
use std::{fs, path::PathBuf};
use tiktools_plugin_loader::host_view::HostViewSession;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let worker = PathBuf::from(args.next().ok_or("pass the worker executable")?);
    let source = fs::read_to_string(args.next().ok_or("pass the fixture source")?)?;
    let (mut session, initial) = HostViewSession::start(&worker, &source).await?;
    assert_eq!(initial["text"], "Count: 0");
    let clicked = session.event(json!({"id":"count","type":"click"})).await?;
    assert_eq!(clicked["text"], "Count: 1");
    session.close().await?;
    println!("View worker start, event, state and close passed");
    Ok(())
}
