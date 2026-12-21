//! Supervision for a data-only view worker. Process boundaries are not OS sandboxes.
use serde_json::{json, Value};
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const FRAME_LIMIT: usize = 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(2);

pub struct HostViewSession {
    child: Child,
    usable: bool,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl HostViewSession {
    /// The caller must supply an already verified worker path and only
    /// authorize scripts it trusts. This adapter is not an admission policy.
    pub async fn start(executable: &Path, source: &str) -> io::Result<(Self, Value)> {
        if !executable.is_absolute() || source.len() >= FRAME_LIMIT {
            return Err(invalid("invalid worker path or source size"));
        }
        let mut child = Command::new(executable)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut session = Self {
            stdin: child
                .stdin
                .take()
                .ok_or_else(|| invalid("missing input pipe"))?,
            stdout: BufReader::new(
                child
                    .stdout
                    .take()
                    .ok_or_else(|| invalid("missing output pipe"))?,
            ),
            child,
            usable: true,
        };
        let hello = timeout(DEADLINE, session.reply()).await??;
        if hello != json!({"type":"ready","version":1}) {
            return Err(invalid("unsupported view worker protocol"));
        }
        let root = session
            .view(json!({"type":"init","version":1,"source":source}))
            .await?;
        Ok((session, root))
    }

    pub async fn event(&mut self, event: Value) -> io::Result<Value> {
        self.view(json!({"type":"event","event":event})).await
    }

    pub async fn close(mut self) -> io::Result<()> {
        if !self.usable {
            self.child.kill().await?;
            return Err(invalid("view worker session was interrupted"));
        }
        let reply = timeout(DEADLINE, self.exchange(json!({"type":"close"}))).await??;
        if reply != json!({"type":"closed"})
            || !timeout(DEADLINE, self.child.wait()).await??.success()
        {
            return Err(invalid("view worker did not close cleanly"));
        }
        Ok(())
    }

    async fn view(&mut self, frame: Value) -> io::Result<Value> {
        if !self.usable {
            let _ = self.child.start_kill();
            return Err(invalid("view worker session was interrupted"));
        }
        // Invalidate before awaiting so dropping this future cannot reuse
        // a partially written frame or read a stale reply on a later call.
        self.usable = false;
        let result = match timeout(DEADLINE, self.exchange(frame)).await {
            Ok(Ok(mut reply)) if reply.get("type").and_then(Value::as_str) == Some("view") => reply
                .as_object_mut()
                .and_then(|obj| obj.remove("value"))
                .ok_or_else(|| invalid("view reply is missing its value")),
            Ok(Ok(_)) => Err(invalid("view worker rejected the request")),
            Ok(Err(err)) => Err(err),
            Err(err) => Err(err.into()),
        };
        // A timed-out or interrupted exchange cannot be retried against
        // this stream because it may still contain a buffered reply.
        if result.is_err() {
            let _ = self.child.start_kill();
        } else {
            self.usable = true;
        }
        result
    }

    async fn exchange(&mut self, frame: Value) -> io::Result<Value> {
        let mut bytes = serde_json::to_vec(&frame)?;
        if bytes.len() >= FRAME_LIMIT {
            return Err(invalid("view request exceeds frame limit"));
        }
        bytes.push(b'\n');
        self.stdin.write_all(&bytes).await?;
        self.stdin.flush().await?;
        self.reply().await
    }

    async fn reply(&mut self) -> io::Result<Value> {
        let mut bytes = Vec::new();
        let n = (&mut self.stdout)
            .take((FRAME_LIMIT + 1) as u64)
            .read_until(b'\n', &mut bytes)
            .await?;
        if n == 0 || n > FRAME_LIMIT || bytes.last() != Some(&b'\n') {
            return Err(invalid("view worker response is missing or too large"));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
