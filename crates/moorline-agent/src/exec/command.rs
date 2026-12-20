use moorline_api::KResult;
use moorline_api::agent::ExecReq;
use moorline_api::shell::{RemotePath, command_line};

/// Longest stdin shown whole in the approval bar.
const STDIN_SHOWN_BYTES: usize = 64 * 1024;

/// The command line `exec` runs. The agent's command goes as written; a working folder or
/// `sudo -n` wrap it for `/bin/sh` with every word quoted, so no login shell reads it differently.
pub fn exec_command(command: &str, cwd: Option<&RemotePath>, sudo: bool) -> KResult<String> {
    match (cwd, sudo) {
        (None, false) => Ok(command.to_owned()),
        (None, true) => command_line(["sudo", "-n", "--", "/bin/sh", "-c", command]),
        (Some(cwd), sudo) => {
            let run = if sudo {
                "cd -- \"$1\" && exec sudo -n -- /bin/sh -c \"$2\""
            } else {
                "cd -- \"$1\" && exec /bin/sh -c \"$2\""
            };
            command_line(["/bin/sh", "-c", run, "sh", cwd.as_str(), command])
        }
    }
}

/// `words` (each quoted) run in the folder `dir`, for a streamed command that has no working
/// folder of its own.
pub fn in_dir<S: AsRef<str>>(dir: &str, words: &[S]) -> KResult<String> {
    let run = [
        "/bin/sh",
        "-c",
        "cd -- \"$1\" && shift && exec \"$@\"",
        "sh",
        dir,
    ];
    command_line(run.into_iter().chain(words.iter().map(AsRef::as_ref)))
}

/// What the approval bar shows: the command whole, where it runs, as whom and what it reads.
pub fn exec_detail(req: &ExecReq) -> String {
    let mut detail = req.command.clone();
    detail.push_str(&context(req));
    if let Some(stdin) = &req.stdin {
        let end = crate::output::floor_boundary(stdin, STDIN_SHOWN_BYTES);
        detail.push_str(&format!(
            "\nstdin ({} bytes):\n{}",
            stdin.len(),
            &stdin[..end]
        ));
        if end < stdin.len() {
            detail.push_str("\n…");
        }
    }
    detail
}

/// The whole invocation, when it is more than the command: allow rules and grants must match
/// the working folder and stdin too, or a grant for `sh` with one script would run any other.
pub fn invocation(req: &ExecReq) -> Option<String> {
    if req.cwd.is_none() && req.stdin.is_none() {
        return None;
    }
    let mut text = req.command.clone();
    if let Some(cwd) = &req.cwd {
        text.push_str(&format!("\n# cwd: {cwd}"));
    }
    if let Some(stdin) = &req.stdin {
        text.push_str(&format!("\n# stdin:\n{stdin}"));
    }
    Some(text)
}

/// What the audit log keeps: the command and its context, the size of stdin but not its text.
pub fn exec_args(req: &ExecReq) -> String {
    let mut args = req.command.clone();
    args.push_str(&context(req));
    if let Some(stdin) = &req.stdin {
        args.push_str(&format!("\nstdin: {} bytes", stdin.len()));
    }
    args
}

fn context(req: &ExecReq) -> String {
    let mut text = String::new();
    if let Some(cwd) = &req.cwd {
        text.push_str(&format!("\ncwd: {cwd}"));
    }
    if req.sudo {
        text.push_str("\nas root: sudo -n");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_command_goes_as_written() {
        assert_eq!(
            exec_command("ls -la | wc -l", None, false).unwrap(),
            "ls -la | wc -l"
        );
    }

    #[test]
    fn cwd_and_sudo_are_quoted_words_for_bin_sh() {
        let cwd = RemotePath::new("/srv/it's here").unwrap();
        let line = exec_command("make build", Some(&cwd), false).unwrap();
        assert_eq!(
            line,
            r#"'/bin/sh' '-c' 'cd -- "$1" && exec /bin/sh -c "$2"' 'sh' '/srv/it'\''s here' 'make build'"#
        );
        let root = exec_command("id -un", None, true).unwrap();
        assert_eq!(root, "'sudo' '-n' '--' '/bin/sh' '-c' 'id -un'");
    }
}
