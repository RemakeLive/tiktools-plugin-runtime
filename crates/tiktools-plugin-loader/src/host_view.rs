//! Experimental Linux sandbox and supervision for a data-only view worker.
use serde_json::{json, Value};
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const FRAME_LIMIT: usize = 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(2);

struct KillOnInterruptedExchange<'a>(Option<&'a mut Child>);

impl Drop for KillOnInterruptedExchange<'_> {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            let _ = child.start_kill();
        }
    }
}

pub struct HostViewSession {
    child: Child,
    usable: bool,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl HostViewSession {
    /// Launch the verified worker in the Linux namespace sandbox.
    ///
    /// The host must verify the executable before calling this function.
    /// Refuses to run on unsupported platforms or if Bubblewrap is unavailable.
    /// This experimental policy is not approval to run arbitrary third-party code.
    pub async fn start(executable: &Path, source: &str) -> io::Result<(Self, Value)> {
        if !executable.is_absolute() || source.len() >= FRAME_LIMIT {
            return Err(invalid("invalid worker path or source size"));
        }
        let mut child = sandbox_command(executable)?
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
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
        let reply = timeout(
            DEADLINE,
            exchange(&mut self.stdin, &mut self.stdout, json!({"type":"close"})),
        )
        .await??;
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
        let mut guard = KillOnInterruptedExchange(Some(&mut self.child));
        let result = match timeout(DEADLINE, exchange(&mut self.stdin, &mut self.stdout, frame))
            .await
        {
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
        if result.is_ok() {
            guard.0 = None;
            self.usable = true;
        }
        result
    }

    async fn reply(&mut self) -> io::Result<Value> {
        read_reply(&mut self.stdout).await
    }
}

async fn exchange(
    stdin: &mut ChildStdin,
    stdout: &mut BufReader<ChildStdout>,
    frame: Value,
) -> io::Result<Value> {
    let mut bytes = serde_json::to_vec(&frame)?;
    if bytes.len() >= FRAME_LIMIT {
        return Err(invalid("view request exceeds frame limit"));
    }
    bytes.push(b'\n');
    stdin.write_all(&bytes).await?;
    stdin.flush().await?;
    read_reply(stdout).await
}

async fn read_reply(reader: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Value> {
    let mut bytes = Vec::new();
    let n = reader
        .take((FRAME_LIMIT + 1) as u64)
        .read_until(b'\n', &mut bytes)
        .await?;
    if n == 0 || n > FRAME_LIMIT || bytes.last() != Some(&b'\n') {
        return Err(invalid("view worker response is missing or too large"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(target_os = "linux")]
fn sandbox_command(executable: &Path) -> io::Result<Command> {
    const BWRAP: &str = "/usr/bin/bwrap";
    if !Path::new(BWRAP).is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Bubblewrap is required for host views",
        ));
    }
    let worker = executable.canonicalize()?;
    if !worker.is_file() {
        return Err(invalid("view worker must be a regular file"));
    }
    let mut command = Command::new(BWRAP);
    command.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--cap-drop",
        "ALL",
        "--clearenv",
    ]);
    // glibc's loader uses distribution-specific paths on Debian and Arch.
    // Only bind system libraries and the verified worker, not the app tree,
    // /proc, the user's home, or any plugin files.
    for path in ["/usr/lib", "/lib", "/lib64"] {
        if Path::new(path).is_dir() {
            command.arg("--ro-bind").arg(path).arg(path);
        }
    }
    command
        .arg("--ro-bind")
        .arg(worker)
        .args(["/worker", "--chdir", "/", "--", "/worker"]);
    Ok(command)
}

#[cfg(not(target_os = "linux"))]
fn sandbox_command(_executable: &Path) -> io::Result<Command> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "host view sandbox is Linux-only",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelled_event_stops_child_without_dropping_session() {
        // A local process fixture consumes input but never returns a response.
        let mut child = Command::new("/bin/sh")
            .args(["-c", "while IFS= read -r line; do :; done"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut session = HostViewSession {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            usable: true,
        };
        let mut event = Box::pin(session.event(json!({"id":"fixture"})));
        assert!(
            std::future::poll_fn(|cx| {
                use std::future::Future;
                std::task::Poll::Ready(event.as_mut().poll(cx).is_pending())
            })
            .await
        );
        drop(event);
        assert!(!session.usable);
        let exit = timeout(Duration::from_secs(1), session.child.wait())
            .await
            .expect("cancelled event must stop the retained session's worker")
            .unwrap();
        assert!(!exit.success());
        assert!(session.event(json!({})).await.is_err());
    }

    #[tokio::test]
    async fn bounded_responses_can_be_read_sequentially() {
        let mut input = &b"{\"type\":\"ready\",\"version\":1}\n{\"type\":\"closed\"}\n"[..];
        assert_eq!(
            read_reply(&mut input).await.unwrap(),
            json!({"type":"ready","version":1})
        );
        assert_eq!(
            read_reply(&mut input).await.unwrap(),
            json!({"type":"closed"})
        );
    }

    #[tokio::test]
    async fn rejects_incomplete_or_oversized_responses() {
        // Whitespace padding makes valid JSON of the chosen frame size.
        let mut at_limit = b"{}".to_vec();
        at_limit.resize(FRAME_LIMIT - 1, b' ');
        at_limit.push(b'\n');
        assert_eq!(
            read_reply(&mut at_limit.as_slice()).await.unwrap(),
            json!({})
        );

        let mut over_limit = at_limit;
        *over_limit.last_mut().unwrap() = b' ';
        over_limit.push(b'\n');
        for mut bytes in [&b""[..], &b"{}"[..], over_limit.as_slice()] {
            assert_eq!(
                read_reply(&mut bytes).await.unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }

    #[tokio::test]
    async fn preflight_rejects_relative_workers_and_oversized_sources() {
        let empty = tempfile::tempdir().unwrap();
        let oversized = " ".repeat(FRAME_LIMIT);
        for (path, source) in [
            (Path::new("relative-worker"), ""),
            (empty.path(), oversized.as_str()),
        ] {
            assert!(matches!(
                HostViewSession::start(path, source).await,
                Err(err) if err.kind() == io::ErrorKind::InvalidData
            ));
        }
    }

    #[tokio::test]
    async fn nonexistent_worker_never_launches() {
        let empty = tempfile::tempdir().unwrap();
        let result =
            HostViewSession::start(&empty.path().join("missing-worker"), "(() => null)").await;
        assert!(matches!(result, Err(err) if matches!(
            err.kind(), io::ErrorKind::NotFound | io::ErrorKind::Unsupported
        )));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sandbox_never_uses_an_unsandboxed_command() {
        if !Path::new("/usr/bin/bwrap").is_file() {
            assert!(
                matches!(sandbox_command(Path::new("/bin/sh")), Err(err) if err.kind() == io::ErrorKind::NotFound)
            );
            return;
        }
        let command = sandbox_command(Path::new("/bin/sh")).unwrap();
        let command = command.as_std();
        assert_eq!(command.get_program(), "/usr/bin/bwrap");
        let args: Vec<_> = command.get_args().collect();
        for flag in [
            "--unshare-all",
            "--die-with-parent",
            "--clearenv",
            "--cap-drop",
        ] {
            assert!(args.iter().any(|arg| *arg == flag));
        }
        for forbidden in ["/home", "/proc", "/run", "/tmp"] {
            assert!(!args.iter().any(|arg| *arg == forbidden));
        }
        assert_eq!(args.last().unwrap(), &"/worker");
    }
}
