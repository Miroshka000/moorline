use crate::agent::*;
use schemars::schema_for;

/// JSON Schema of the tool's request type.
pub(super) fn input_schema(tool: ToolName) -> serde_json::Value {
    let schema = match tool {
        ToolName::HostsList => schema_for!(HostsListReq),
        ToolName::HostStatus | ToolName::DockerImages => schema_for!(HostReq),
        ToolName::Exec => schema_for!(ExecReq),
        ToolName::JobStatus => schema_for!(JobStatusReq),
        ToolName::JobCancel => schema_for!(JobReq),
        ToolName::FsList => schema_for!(FsListReq),
        ToolName::FsRead => schema_for!(FsReadReq),
        ToolName::FsWrite => schema_for!(FsWriteReq),
        ToolName::FsOp => schema_for!(FsOpReq),
        ToolName::Transfer => schema_for!(TransferReq),
        ToolName::TransferStatus => schema_for!(TransferStatusReq),
        ToolName::DockerPs => schema_for!(DockerPsReq),
        ToolName::DockerLogs => schema_for!(DockerLogsReq),
        ToolName::DockerContainerAction => schema_for!(DockerContainerReq),
        ToolName::DockerImageAction => schema_for!(DockerImageReq),
        ToolName::DockerCompose => schema_for!(DockerComposeReq),
        ToolName::DockerImageTransfer => schema_for!(DockerImageTransferReq),
        ToolName::ServiceStatus => schema_for!(ServiceReq),
        ToolName::ServiceAction => schema_for!(ServiceActionReq),
        ToolName::Logs => schema_for!(LogsReq),
        ToolName::ForwardOpen => schema_for!(ForwardOpenReq),
        ToolName::ForwardList => schema_for!(ForwardListReq),
        ToolName::ForwardClose => schema_for!(ForwardCloseReq),
        ToolName::AuditTail => schema_for!(AuditTailReq),
    };
    schema.to_value()
}
