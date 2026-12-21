use super::{Log, Touch};
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::forward::{ForwardInfo, ForwardManager, ForwardSpec};
use moorline_api::ids::ForwardId;
use std::sync::Arc;

/// Logs forwards opened and closed, with their host, then passes them on.
pub struct Forwards {
    inner: Arc<dyn ForwardManager>,
    log: Log,
}

impl Forwards {
    pub fn new(inner: Arc<dyn ForwardManager>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl ForwardManager for Forwards {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId> {
        let host = Some(spec.host);
        self.log.push(Touch::Change {
            host,
            what: "forward",
        });
        self.inner.open(spec).await
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        let host = self
            .inner
            .list()
            .into_iter()
            .find(|forward| forward.id == id)
            .map(|forward| forward.spec.host);
        self.log.push(Touch::Change {
            host,
            what: "forward closed",
        });
        self.inner.close(id).await
    }

    fn list(&self) -> Vec<ForwardInfo> {
        self.inner.list()
    }
}
