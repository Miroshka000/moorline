//! Docker command lines the panel sends over SSH `exec`. Every word goes through
//! `moorline_api::shell::command_line`; container and image names arrive as validated types.
//! No shell syntax of the login shell is used (fish and tcsh read the lines like sh does):
//! the one redirection (`2>&1` for logs) lives in a fixed `sh -c` script whose inputs are
//! positional parameters.

use moorline_api::KResult;
use moorline_api::agent::ContainerAction;
use moorline_api::shell::{DockerName, ImageRef, command_line};

/// Lines of logs the panel fetches at once.
pub const LOG_LINES: u32 = 200;
/// One JSON object per line, the format both list commands print.
const JSON_LINES: &str = "{{json .}}";
/// `docker logs` with stderr merged into stdout in order; `$1` = tail, `$2` = container.
const LOGS_SCRIPT: &str = r#"exec docker logs --tail "$1" -- "$2" 2>&1"#;

/// All containers, running or not.
pub fn list_containers() -> KResult<String> {
    command_line(["docker", "ps", "--all", "--format", JSON_LINES])
}

/// Local images.
pub fn list_images() -> KResult<String> {
    command_line(["docker", "images", "--format", JSON_LINES])
}

/// The last `tail` lines a container wrote, stdout and stderr together.
pub fn logs(container: &DockerName, tail: u32) -> KResult<String> {
    let tail = tail.to_string();
    command_line(["sh", "-c", LOGS_SCRIPT, "sh", &tail, container.as_str()])
}

/// `docker start|stop|restart|pause|unpause|rm -- <container>`. Removing never forces: a running
/// container has to be stopped first.
pub fn container_action(action: &ContainerAction, container: &DockerName) -> KResult<String> {
    let verb = match action {
        ContainerAction::Start => "start",
        ContainerAction::Stop => "stop",
        ContainerAction::Restart => "restart",
        ContainerAction::Pause => "pause",
        ContainerAction::Unpause => "unpause",
        ContainerAction::Remove => "rm",
    };
    command_line(["docker", verb, "--", container.as_str()])
}

/// `docker rmi -- <image>` (never forced).
pub fn remove_image(image: &ImageRef) -> KResult<String> {
    command_line(["docker", "rmi", "--", image.as_str()])
}

/// `docker pull -- <image>`.
pub fn pull_image(image: &ImageRef) -> KResult<String> {
    command_line(["docker", "pull", "--", image.as_str()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::test_corpus;

    #[test]
    fn list_commands_quote_the_go_template() {
        assert_eq!(
            list_containers().unwrap(),
            "'docker' 'ps' '--all' '--format' '{{json .}}'"
        );
        assert_eq!(
            list_images().unwrap(),
            "'docker' 'images' '--format' '{{json .}}'"
        );
    }

    #[test]
    fn logs_pass_inputs_as_positional_parameters() {
        let name = DockerName::new("shop-web-1").unwrap();
        assert_eq!(
            logs(&name, 200).unwrap(),
            r#"'sh' '-c' 'exec docker logs --tail "$1" -- "$2" 2>&1' 'sh' '200' 'shop-web-1'"#
        );
    }

    #[test]
    fn actions_end_options_before_the_name() {
        let name = DockerName::new("ticker").unwrap();
        assert_eq!(
            container_action(&ContainerAction::Remove, &name).unwrap(),
            "'docker' 'rm' '--' 'ticker'"
        );
        let image = ImageRef::new("ghcr.io/acme/shop:1.4.2").unwrap();
        assert_eq!(
            remove_image(&image).unwrap(),
            "'docker' 'rmi' '--' 'ghcr.io/acme/shop:1.4.2'"
        );
        assert_eq!(
            pull_image(&image).unwrap(),
            "'docker' 'pull' '--' 'ghcr.io/acme/shop:1.4.2'"
        );
    }

    #[test]
    fn the_injection_corpus_never_becomes_a_name() {
        for input in test_corpus::all() {
            assert!(DockerName::new(input).is_err(), "container {input:?}");
            assert!(ImageRef::new(input).is_err(), "image {input:?}");
        }
    }
}
