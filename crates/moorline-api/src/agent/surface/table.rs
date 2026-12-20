//! The one table of agent tools. Adding a tool: one row here, plus its request and result
//! types in `agent/tools/`.

use super::CallContext;
use crate::agent::tools::*;
use crate::forward::ForwardInfo;
use crate::ids::{ForwardId, JobId, TransferId};
use crate::model::AuditEntry;
use crate::sftp::TransferProgress;
use crate::{KError, KResult};
use serde::Serialize;
use serde::de::DeserializeOwned;

agent_tools! {
    HostsList => "hosts_list", hosts_list(HostsListReq) -> Vec<HostSummary>,
        "List saved hosts you may use: id, label, address, mode. Filter by tag or text.";
    HostStatus => "host_status", host_status(HostReq) -> HostStatus,
        "OS, uptime, load, memory, disks and whether docker/systemd exist. Start here.";
    Exec => "exec", exec(ExecReq) -> ExecResult,
        "Run a shell command. Long runs turn into a job (poll job_status); output keeps head and tail.";
    JobStatus => "job_status", job_status(JobStatusReq) -> JobStatus,
        "Output and state of a background job. Pass stdout_next/stderr_next back to continue.";
    JobCancel => "job_cancel", job_cancel(JobReq) -> (),
        "Stop a background job and kill its remote processes.";
    FsList => "fs_list", fs_list(FsListReq) -> FsListResult,
        "List a remote directory, paged by cursor.";
    FsRead => "fs_read", fs_read(FsReadReq) -> FsReadResult,
        "Read a remote file by lines; continue with next_cursor. sha256 is set when the whole file came back.";
    FsWrite => "fs_write", fs_write(FsWriteReq) -> (),
        "Write a remote file atomically. Pass expect_sha256 from fs_read to keep others' changes.";
    FsOp => "fs_op", fs_op(FsOpReq) -> (),
        "mkdir, remove, rename or chmod a remote path.";
    Transfer => "transfer", transfer(TransferReq) -> TransferId,
        "Copy files between hosts, or between a host and this computer. Returns a transfer id.";
    TransferStatus => "transfer_status", transfer_status(TransferStatusReq) -> TransferProgress,
        "Progress of a transfer.";
    DockerPs => "docker_ps", docker_ps(DockerPsReq) -> Vec<Container>,
        "Containers on a host; all=true includes stopped ones.";
    DockerLogs => "docker_logs", docker_logs(DockerLogsReq) -> TextResult,
        "Logs of a container: tail, since, grep.";
    DockerContainerAction => "docker_container_action",
        docker_container_action(DockerContainerReq) -> TextResult,
        "start, stop, restart, pause, unpause or remove a container.";
    DockerImages => "docker_images", docker_images(HostReq) -> Vec<DockerImage>,
        "Images on a host.";
    DockerImageAction => "docker_image_action", docker_image_action(DockerImageReq) -> ExecResult,
        "pull, push, remove, tag, build or prune images.";
    DockerCompose => "docker_compose", docker_compose(DockerComposeReq) -> ExecResult,
        "docker compose up, down, ps, logs, pull, restart or config in a project directory.";
    DockerImageTransfer => "docker_image_transfer",
        docker_image_transfer(DockerImageTransferReq) -> JobId,
        "Copy an image to another host (docker save | docker load), no registry. Returns a job.";
    ServiceStatus => "service_status", service_status(ServiceReq) -> ServiceStatus,
        "State of a systemd unit and its recent log.";
    ServiceAction => "service_action", service_action(ServiceActionReq) -> ServiceStatus,
        "start, stop, restart, reload, enable or disable a systemd unit.";
    Logs => "logs", logs(LogsReq) -> TextResult,
        "journald (optionally one unit) or a log file: since, lines, grep.";
    ForwardOpen => "forward_open", forward_open(ForwardOpenReq) -> ForwardId,
        "Open a port forward (local, remote or SOCKS). It closes itself after ttl_minutes.";
    ForwardList => "forward_list", forward_list(ForwardListReq) -> Vec<ForwardInfo>,
        "Port forwards you may see.";
    ForwardClose => "forward_close", forward_close(ForwardCloseReq) -> (),
        "Close a port forward you opened.";
    AuditTail => "audit_tail", audit_tail(AuditTailReq) -> Vec<AuditEntry>,
        "Recent agent actions from the audit log.";
}

fn decode_request<T: DeserializeOwned>(tool: ToolName, params: serde_json::Value) -> KResult<T> {
    serde_json::from_value(params).map_err(|e| KError::Invalid(format!("{tool}: {e}")))
}

fn encode_result<T: Serialize>(result: T) -> KResult<serde_json::Value> {
    serde_json::to_value(result).map_err(|e| KError::Internal(format!("encoding a result: {e}")))
}
