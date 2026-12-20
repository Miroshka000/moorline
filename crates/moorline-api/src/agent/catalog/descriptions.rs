use crate::agent::ToolName;

/// One or two short lines per tool: MCP clients show them to the model on every turn.
pub(super) fn description(tool: ToolName) -> &'static str {
    match tool {
        ToolName::HostsList => {
            "List saved hosts you may use: id, label, address, mode. Filter by tag or text."
        }
        ToolName::HostStatus => {
            "OS, uptime, load, memory, disks and whether docker/systemd exist. Start here."
        }
        ToolName::Exec => {
            "Run a shell command. Long runs turn into a job (poll job_status); output keeps head and tail."
        }
        ToolName::JobStatus => {
            "Output and state of a background job. Pass stdout_next/stderr_next back to continue."
        }
        ToolName::JobCancel => "Stop a background job and kill its remote processes.",
        ToolName::FsList => "List a remote directory, paged by cursor.",
        ToolName::FsRead => {
            "Read a remote file by lines. sha256 is set when the whole file came back."
        }
        ToolName::FsWrite => {
            "Write a remote file atomically (up to 1 MiB). Pass expect_sha256 from fs_read to keep others' changes."
        }
        ToolName::FsOp => "mkdir, remove, rename or chmod a remote path.",
        ToolName::Transfer => {
            "Copy files between hosts, or between a host and this computer. Returns a transfer id."
        }
        ToolName::TransferStatus => "Progress of a transfer.",
        ToolName::DockerPs => "Containers on a host; all=true includes stopped ones.",
        ToolName::DockerLogs => "Logs of a container: tail, since, grep.",
        ToolName::DockerContainerAction => {
            "start, stop, restart, pause, unpause or remove a container."
        }
        ToolName::DockerImages => "Images on a host.",
        ToolName::DockerImageAction => "pull, push, remove, tag, build or prune images.",
        ToolName::DockerCompose => {
            "docker compose up, down, ps, logs, pull, restart or config in a project directory."
        }
        ToolName::DockerImageTransfer => {
            "Copy an image to another host (docker save | docker load), no registry. Returns a job."
        }
        ToolName::ServiceStatus => "State of a systemd unit and its recent log.",
        ToolName::ServiceAction => {
            "start, stop, restart, reload, enable or disable a systemd unit."
        }
        ToolName::Logs => "journald (optionally one unit) or a log file: since, lines, grep.",
        ToolName::ForwardOpen => {
            "Open a port forward (local, remote or SOCKS). It closes itself after ttl_minutes."
        }
        ToolName::ForwardList => "Port forwards you may see.",
        ToolName::ForwardClose => "Close a port forward you opened.",
        ToolName::AuditTail => "Recent agent actions from the audit log.",
    }
}
