use super::{PathCall, PathPart};
use crate::call::CallPlan;
use crate::output::REDACTED;
use crate::remote::{LastLink, split_parent};
use crate::service::AgentServiceImpl;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use moorline_api::agent::{CallContext, FsWriteReq, MAX_FS_WRITE_BYTES, ToolName};
use moorline_api::sftp::RemoteFs;
use moorline_api::{KError, KResult};
use sha2::{Digest, Sha256};

impl AgentServiceImpl {
    /// `fs_write`: an atomic write over SFTP to the real path the policy checked.
    pub(crate) async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()> {
        let tool = ToolName::FsWrite;
        let path = req.path.as_str();
        let payload = decode(&req);
        let args = match &payload {
            Ok(data) => format!("{path} ({} bytes, sha256 {})", data.len(), sha256(data)),
            Err(_) => path.to_owned(),
        };
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let mut plan = CallPlan::new(tool, args);
        let data = match payload {
            Ok(data) => data,
            Err(error) => return self.gate.fail(cx, &plan, error).await,
        };
        plan = plan.with_detail(detail(path, req.mode, &data));
        let part = PathPart {
            path,
            last: LastLink::Follow,
            class: req.class(),
        };
        let PathCall {
            plan,
            ticket,
            connected,
            real,
        } = self.authorize_path(cx, plan, &host, part).await?;
        let result = write(connected.fs.as_ref(), &real, data, &req).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

async fn write(fs: &dyn RemoteFs, path: &str, data: Vec<u8>, req: &FsWriteReq) -> KResult<()> {
    if req.create_dirs
        && let Some((parent, _)) = split_parent(path)
    {
        fs.mkdir(parent, true).await?;
    }
    fs.write_file(path, Bytes::from(data), req.mode, req.expect_sha256.clone())
        .await
}

/// The bytes to write. Text that still holds the redaction marker came from a redacted read:
/// writing it back would replace real secrets with the marker.
fn decode(req: &FsWriteReq) -> KResult<Vec<u8>> {
    let data = if req.is_base64 {
        STANDARD
            .decode(req.content.trim())
            .map_err(|e| KError::Invalid(format!("content is not base64: {e}")))?
    } else {
        if req.content.contains(REDACTED) {
            return Err(KError::Invalid(format!(
                "content holds {REDACTED} from a redacted read: write the real values or leave \
                 those lines out"
            )));
        }
        req.content.as_bytes().to_vec()
    };
    if data.len() as u64 > MAX_FS_WRITE_BYTES {
        return Err(KError::Invalid(format!(
            "content is over {MAX_FS_WRITE_BYTES} bytes"
        )));
    }
    Ok(data)
}

/// The approval shows the path, the mode and the whole text (binary: its size and hash).
fn detail(path: &str, mode: Option<u32>, data: &[u8]) -> String {
    let mode = mode.map(|m| format!(" (mode {m:o})")).unwrap_or_default();
    match std::str::from_utf8(data) {
        Ok(text) => format!("{path}{mode}\n{text}"),
        Err(_) => format!(
            "{path}{mode}\nbinary, {} bytes, sha256 {}",
            data.len(),
            sha256(data)
        ),
    }
}

fn sha256(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::shell::RemotePath;

    fn req(content: &str, is_base64: bool) -> FsWriteReq {
        FsWriteReq {
            host: "web".into(),
            path: RemotePath::new("/srv/a").unwrap(),
            content: content.into(),
            is_base64,
            mode: None,
            expect_sha256: None,
            create_dirs: false,
        }
    }

    #[test]
    fn content_is_decoded_and_checked() {
        assert_eq!(decode(&req("hi", false)).unwrap(), b"hi");
        assert_eq!(decode(&req("aGk=", true)).unwrap(), b"hi");
        assert!(decode(&req("%%", true)).is_err());
        let redacted = format!("PASSWORD={REDACTED}\n");
        assert!(matches!(
            decode(&req(&redacted, false)),
            Err(KError::Invalid(_))
        ));
    }

    #[test]
    fn detail_shows_text_whole_and_binary_by_hash() {
        assert_eq!(detail("/a", Some(0o644), b"x=1"), "/a (mode 644)\nx=1");
        assert!(detail("/a", None, &[0xff, 0xfe]).starts_with("/a\nbinary, 2 bytes, sha256 "));
    }
}
