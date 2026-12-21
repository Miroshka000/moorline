//! The gallery's pages: one panel each, on the fake core's demo hosts.

use gpui::{AnyView, AppContext as _, Context, Entity, Subscription, Window};
use moorline_api::core::Core;
use moorline_testkit::fixtures::ids;
use moorline_ui_panels::{
    DockerPanel, ForwardsPanel, HostEditor, ImportWizard, KeyManager, SftpPanel, SnippetsEvent,
    SnippetsPanel,
};

/// Every panel, in the order of the list on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    HostEditor,
    NewHost,
    Sftp,
    Forwards,
    Docker,
    Snippets,
    Import,
    Keys,
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::HostEditor,
        Page::NewHost,
        Page::Sftp,
        Page::Forwards,
        Page::Docker,
        Page::Snippets,
        Page::Import,
        Page::Keys,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::HostEditor => "Host editor (db-1)",
            Page::NewHost => "New host",
            Page::Sftp => "SFTP: web-1 ↔ web-2",
            Page::Forwards => "Forwards",
            Page::Docker => "Docker (web-1)",
            Page::Snippets => "Snippets (web-2)",
            Page::Import => "Import ~/.ssh/config",
            Page::Keys => "Keys",
        }
    }

    /// The name `--page` takes, also used for screenshot file names.
    pub fn slug(self) -> &'static str {
        match self {
            Page::HostEditor => "host-editor",
            Page::NewHost => "new-host",
            Page::Sftp => "sftp",
            Page::Forwards => "forwards",
            Page::Docker => "docker",
            Page::Snippets => "snippets",
            Page::Import => "import",
            Page::Keys => "keys",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.slug() == slug)
    }
}

/// Creates the panel of `page`; `on_paste` hears what the snippets panel would type into a
/// terminal.
pub fn open_page<V: 'static>(
    page: Page,
    core: Core,
    window: &mut Window,
    cx: &mut Context<V>,
    on_paste: impl Fn(&mut V, String, &mut Context<V>) + 'static,
) -> (AnyView, Option<Subscription>) {
    let view: AnyView = match page {
        Page::HostEditor => cx
            .new(|cx| HostEditor::new(core, Some(ids::DB_1), window, cx))
            .into(),
        Page::NewHost => cx.new(|cx| HostEditor::new(core, None, window, cx)).into(),
        Page::Sftp => cx
            .new(|cx| SftpPanel::new(core, Some(ids::WEB_1), Some(ids::WEB_2), window, cx))
            .into(),
        Page::Forwards => cx
            .new(|cx| ForwardsPanel::new(core, None, window, cx))
            .into(),
        Page::Docker => cx
            .new(|cx| DockerPanel::new(core, ids::WEB_1, window, cx))
            .into(),
        Page::Snippets => {
            let (panel, subscription) = open_snippets(core, window, cx, on_paste);
            return (panel.into(), Some(subscription));
        }
        Page::Import => cx.new(|cx| ImportWizard::new(core, window, cx)).into(),
        Page::Keys => cx
            .new(|cx| KeyManager::new(core, None, None, window, cx))
            .into(),
    };
    (view, None)
}

/// The snippets of `web-2`; what they would type into a terminal goes to `on_paste`.
fn open_snippets<V: 'static>(
    core: Core,
    window: &mut Window,
    cx: &mut Context<V>,
    on_paste: impl Fn(&mut V, String, &mut Context<V>) + 'static,
) -> (Entity<SnippetsPanel>, Subscription) {
    let panel = cx.new(|cx| SnippetsPanel::new(core, Some(ids::WEB_2), window, cx));
    let subscription = cx.subscribe(&panel, move |this, _, event: &SnippetsEvent, cx| {
        let SnippetsEvent::Paste { text, run } = event;
        let shown = if *run {
            format!("{text} [Enter]")
        } else {
            text.clone()
        };
        on_paste(this, shown, cx);
    });
    (panel, subscription)
}
