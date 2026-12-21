//! `ProxyCommand`: a local process whose stdin and stdout carry the SSH connection. Runs through
//! the platform shell like OpenSSH runs it (`/bin/sh -c 'exec …'`, `cmd /D /S /C "…"`).

use moorline_api::model::Host;
use moorline_api::{KError, KResult};
use std::io;
use std::pin::Pin;
use std::process::Stdio;
use std::task::{Context, Poll};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader, ReadBuf};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Longest stderr line of the command that reaches the log.
const MAX_LOGGED_LINE: usize = 200;

/// `%h`, `%p`, `%r` and `%%` replaced as OpenSSH does; other `%` sequences stay as written.
pub(crate) fn expand(template: &str, host: &Host) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('h') => out.push_str(&host.address),
            Some('p') => out.push_str(&host.port.to_string()),
            Some('r') => out.push_str(&host.username),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// The running command; killed when dropped.
pub(crate) struct CommandStream {
    _child: Child,
    /// Dropped on shutdown: only closing the pipe gives the command EOF.
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
}

/// Starts `command` (already expanded) through the platform shell.
pub(crate) fn spawn(command: &str) -> KResult<CommandStream> {
    let mut child = shell(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| KError::Connection(format!("ProxyCommand did not start: {e}")))?;
    let missing = || KError::Internal("ProxyCommand pipes were not created".into());
    let stdin = child.stdin.take().ok_or_else(missing)?;
    let stdout = child.stdout.take().ok_or_else(missing)?;
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(log_stderr(stderr));
    }
    Ok(CommandStream {
        _child: child,
        stdin: Some(stdin),
        stdout,
    })
}

#[cfg(unix)]
fn shell(command: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.arg("-c").arg(format!("exec {command}"));
    shell
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    /// No console window flashes up for a GUI app.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut shell = Command::new("cmd");
    // `/S` strips exactly the outer quotes and runs the rest as written.
    shell
        .args(["/D", "/S", "/C"])
        .raw_arg(format!("\"{command}\""))
        .creation_flags(CREATE_NO_WINDOW);
    shell
}

/// The command's complaints, for the log; they can explain a failed connect.
async fn log_stderr(stderr: tokio::process::ChildStderr) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line: String = line.chars().take(MAX_LOGGED_LINE).collect();
        tracing::debug!(%line, "ProxyCommand stderr");
    }
}

impl AsyncRead for CommandStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(cx, buf)
    }
}

fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "ProxyCommand input is closed")
}

impl AsyncWrite for CommandStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.stdin.as_mut() {
            Some(stdin) => Pin::new(stdin).poll_write(cx, buf),
            None => Poll::Ready(Err(closed())),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.stdin.as_mut() {
            Some(stdin) => Pin::new(stdin).poll_flush(cx),
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Some(stdin) = self.stdin.as_mut() {
            std::task::ready!(Pin::new(stdin).poll_flush(cx))?;
        }
        self.stdin = None;
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::new_host;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn expands_like_openssh() {
        let mut host = new_host("t", "target-a");
        host.port = 2222;
        host.username = "tester".into();
        assert_eq!(
            expand("ssh -W %h:%p -l %r bastion %% %x %", &host),
            "ssh -W target-a:2222 -l tester bastion % %x %"
        );
    }

    #[tokio::test]
    async fn the_command_carries_the_bytes() {
        // `sort` reads stdin to EOF and prints it: on Windows and on Unix alike.
        let mut stream = spawn("sort").unwrap();
        stream.write_all(b"b\na\n").await.unwrap();
        stream.shutdown().await.unwrap();
        assert!(stream.write_all(b"late").await.is_err());
        let mut out = String::new();
        let read = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            stream.read_to_string(&mut out),
        );
        read.await.expect("the command saw EOF").unwrap();
        assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["a", "b"]);
    }
}
