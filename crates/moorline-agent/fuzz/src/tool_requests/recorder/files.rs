use super::Log;
use super::file::File;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ids::SessionId;
use moorline_api::sftp::{RemoteFs, RemoteFsFactory};
use std::sync::Arc;

/// Hands out file systems that log every call with the host they belong to.
pub struct Files {
    inner: Arc<dyn RemoteFsFactory>,
    log: Log,
}

impl Files {
    pub fn new(inner: Arc<dyn RemoteFsFactory>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl RemoteFsFactory for Files {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        let inner = self.inner.fs(session).await?;
        let host = self.log.host(session);
        Ok(Arc::new(File::new(inner, host, self.log.clone())))
    }
}
