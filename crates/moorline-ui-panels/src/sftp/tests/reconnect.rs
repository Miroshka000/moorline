//! A pane whose session dropped lists again on a new one, a typed `~` included. The fake file
//! system keeps working after its session ends, so here it is wrapped to fail like SFTP does.

use super::{HOME, fake_with_report, go_to, open_panel, panes, shows};
use crate::sftp::FilePane;
use crate::test_support::{enter_tokio, on_tokio, wait_until};
use async_trait::async_trait;
use bytes::Bytes;
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_api::event::SessionState;
use moorline_api::ids::SessionId;
use moorline_api::sftp::{FileEntry, RemoteFs, RemoteFsFactory};
use moorline_api::ssh::SessionManager;
use moorline_api::{KError, KResult};
use moorline_testkit::fixtures::ids;
use std::sync::Arc;

/// Opens the fake file system, which answers `Disconnected` once its session is over.
struct EndingFsFactory {
    inner: Arc<dyn RemoteFsFactory>,
    sessions: Arc<dyn SessionManager>,
}

#[async_trait]
impl RemoteFsFactory for EndingFsFactory {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        let inner = self.inner.fs(session).await?;
        let sessions = self.sessions.clone();
        Ok(Arc::new(EndingFs {
            inner,
            sessions,
            session,
        }))
    }
}

struct EndingFs {
    inner: Arc<dyn RemoteFs>,
    sessions: Arc<dyn SessionManager>,
    session: SessionId,
}

impl EndingFs {
    fn live(&self) -> KResult<&dyn RemoteFs> {
        let live = self
            .sessions
            .sessions()
            .iter()
            .any(|info| info.id == self.session && info.state == SessionState::Connected);
        if live {
            Ok(self.inner.as_ref())
        } else {
            Err(KError::Disconnected)
        }
    }
}

#[async_trait]
impl RemoteFs for EndingFs {
    async fn canonicalize(&self, path: &str) -> KResult<String> {
        self.live()?.canonicalize(path).await
    }
    async fn home_dir(&self) -> KResult<String> {
        self.live()?.home_dir().await
    }
    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        self.live()?.list(path).await
    }
    async fn stat(&self, path: &str) -> KResult<FileEntry> {
        self.live()?.stat(path).await
    }
    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes> {
        self.live()?.read_range(path, offset, len).await
    }
    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()> {
        let fs = self.live()?;
        fs.write_file(path, data, mode, expect_sha256).await
    }
    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()> {
        self.live()?.mkdir(path, recursive).await
    }
    async fn remove(&self, path: &str, recursive: bool) -> KResult<()> {
        self.live()?.remove(path, recursive).await
    }
    async fn rename(&self, from: &str, to: &str) -> KResult<()> {
        self.live()?.rename(from, to).await
    }
    async fn chmod(&self, path: &str, mode: u32) -> KResult<()> {
        self.live()?.chmod(path, mode).await
    }
    async fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        self.live()?.symlink(target, link).await
    }
}

fn drop_sessions(core: &Core) {
    let sessions = core.sessions.clone();
    on_tokio(async move {
        for info in sessions.sessions() {
            sessions.disconnect(info.id).await.unwrap();
        }
    });
}

/// Types `path`, waits for the listing; returns the pane's notice text.
fn list(cx: &mut VisualTestContext, pane: &Entity<FilePane>, path: &str) -> Option<String> {
    let before = pane.read_with(cx, |pane, _| pane.generation);
    go_to(cx, pane, path);
    wait_until(cx, "the listing", |cx| {
        pane.read_with(cx, |pane, _| pane.generation > before && !pane.loading)
    });
    pane.read_with(cx, |pane, _| {
        pane.notice.as_ref().map(|n| n.text.to_string())
    })
}

#[gpui::test]
fn a_dropped_session_is_opened_again_for_a_typed_path(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    let mut core = fake.core.clone();
    core.fs = Arc::new(EndingFsFactory {
        inner: fake.core.fs.clone(),
        sessions: fake.core.sessions.clone(),
    });
    let (panel, cx) = open_panel(cx, core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    let [left, _] = panes(cx, &panel);
    for path in [HOME, "~"] {
        drop_sessions(&core);
        assert_eq!(list(cx, &left, path), None, "{path}");
        assert!(shows(cx, &left, "p10-report.txt"), "{path}");
    }
}
