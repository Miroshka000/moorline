use super::touch::remote_host;
use super::{Log, Touch};
use async_trait::async_trait;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferEngine, TransferProgress, TransferSpec};
use moorline_api::{KError, KResult};
use std::sync::Arc;

/// Logs every transfer; one that touches this machine is refused instead of started.
pub struct Transfers {
    inner: Arc<dyn TransferEngine>,
    log: Log,
}

impl Transfers {
    pub fn new(inner: Arc<dyn TransferEngine>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl TransferEngine for Transfers {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId> {
        let local = remote_host(&spec.source).is_none() || remote_host(&spec.destination).is_none();
        self.log.push(Touch::Transfer { spec: spec.clone() });
        if local {
            return Err(KError::Internal(
                "the fuzz harness never copies files of this machine".to_owned(),
            ));
        }
        self.inner.start(spec).await
    }

    async fn pause(&self, id: TransferId) -> KResult<()> {
        self.inner.pause(id).await
    }

    async fn resume(&self, id: TransferId) -> KResult<()> {
        self.inner.resume(id).await
    }

    async fn cancel(&self, id: TransferId) -> KResult<()> {
        self.inner.cancel(id).await
    }

    fn status(&self, id: TransferId) -> Option<TransferProgress> {
        self.inner.status(id)
    }

    fn list(&self) -> Vec<TransferProgress> {
        self.inner.list()
    }
}
