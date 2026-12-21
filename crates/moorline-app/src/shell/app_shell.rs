use super::{Course, Crossing};
use crate::approvals::{ApprovalFeed, FeedUpdate};
use crate::brand::Harbor;
use crate::hosts::HostDirectory;
use crate::interaction::{Question, QuestionDesk};
use crate::prefs::Prefs;
use crate::services::{EventHub, HubEvent, Services};
use crate::theme::apply_appearance;
use crate::unlock::{UnlockView, Unlocked};
use crate::workspace::Workspace;
use gpui::{AppContext as _, Context, Entity, Focusable as _, Subscription, Window};
use moorline_api::event::CoreEvent;
use moorline_api::settings::ThemeMode;
use moorline_api::store::VaultStatus;
use tokio::sync::mpsc;

/// The window's root: the unlock screen while the vault is closed, the workspace once it is open.
/// Locking hides the workspace without closing its sessions; unlocking shows it again. Between
/// the two the boat sails: out of the harbor, the workspace appearing behind it, and home.
pub struct AppShell {
    pub(super) unlock: Option<Entity<UnlockView>>,
    pub(super) workspace: Option<Entity<Workspace>>,
    directory: Entity<HostDirectory>,
    feed: Entity<ApprovalFeed>,
    /// The boat's way between the two screens, while it is on its way.
    pub(super) crossing: Option<Crossing>,
    /// The unlock screen while the sea runs over its quay.
    pub(super) quay: Option<Entity<UnlockView>>,
    /// On this way out the wave has already passed the small boat in the corner.
    pub(super) corner_is_free: bool,
    /// Shows the core's questions; kept alive with the window.
    _desk: Entity<QuestionDesk>,
    _subscriptions: Vec<Subscription>,
    /// The current unlock screen's; replaced with the screen.
    _unlock_subscription: Option<Subscription>,
}

impl AppShell {
    /// The root: the unlock screen or the workspace, whichever the vault's state asks for.
    pub fn new(
        feed_updates: mpsc::UnboundedReceiver<FeedUpdate>,
        questions: mpsc::UnboundedReceiver<Question>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let services = Services::global(cx);
        let broker = services.approvals.clone();
        let hub = services.events.clone();
        let directory = cx.new(HostDirectory::new);
        let feed =
            cx.new(|cx| ApprovalFeed::new(broker, directory.clone(), feed_updates, window, cx));
        let desk = cx.new(|cx| QuestionDesk::new(questions, directory.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&hub, window, Self::on_core_event),
            cx.observe_window_appearance(window, |_, _, cx| {
                // "System" follows the OS when it switches between light and dark.
                if Prefs::settings(cx).theme == ThemeMode::System {
                    let settings = Prefs::settings(cx).clone();
                    apply_appearance(&settings, cx);
                }
            }),
        ];
        let mut shell = Self {
            unlock: None,
            workspace: None,
            directory,
            feed,
            crossing: None,
            quay: None,
            corner_is_free: false,
            _desk: desk,
            _subscriptions: subscriptions,
            _unlock_subscription: None,
        };
        shell.follow_vault(window, cx);
        shell
    }

    /// The workspace, once the vault was opened.
    pub fn workspace(&self) -> Option<&Entity<Workspace>> {
        self.workspace.as_ref()
    }

    /// The unlock screen while the vault is closed.
    pub fn unlock_view(&self) -> Option<&Entity<UnlockView>> {
        self.unlock.as_ref()
    }

    /// The approval feed (it outlives locking).
    pub fn feed(&self) -> &Entity<ApprovalFeed> {
        &self.feed
    }

    fn on_core_event(
        &mut self,
        _: &Entity<EventHub>,
        event: &HubEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            HubEvent::Core(CoreEvent::VaultUnlocked) => self.show_workspace(window, cx),
            HubEvent::Core(CoreEvent::VaultLocked) => {
                self.show_unlock(VaultStatus::Locked, window, cx);
            }
            HubEvent::Core(CoreEvent::AgentSettingsChanged) => Prefs::reload_agent(cx),
            HubEvent::Core(CoreEvent::SettingsChanged) => Prefs::reload_settings(cx),
            HubEvent::Resync => {
                Prefs::reload_settings(cx);
                Prefs::reload_agent(cx);
                // A lost VaultLocked/VaultUnlocked would leave the wrong screen up.
                self.follow_vault(window, cx);
            }
            HubEvent::Core(_) => {}
        }
    }

    /// Shows what the vault's current state asks for.
    fn follow_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Services::global(cx).core.vault.status() {
            VaultStatus::Unlocked => self.show_workspace(window, cx),
            status => self.show_unlock(status, window, cx),
        }
    }

    fn show_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unlock = self.unlock.take();
        if unlock.is_none() && self.workspace.is_some() {
            return;
        }
        if let Some(unlock) = unlock {
            let harbor = unlock.read(cx).harbor();
            self.set_out(Course::Out, harbor, cx);
            self.quay = self.crossing.is_some().then_some(unlock);
        }
        Prefs::reload_agent(cx);
        let workspace = match &self.workspace {
            Some(workspace) => workspace.clone(),
            None => {
                let (directory, feed) = (self.directory.clone(), self.feed.clone());
                let workspace = cx.new(|cx| Workspace::new(directory, feed, window, cx));
                self.workspace = Some(workspace.clone());
                workspace
            }
        };
        workspace.update(cx, |workspace, cx| workspace.focus_active(window, cx));
        cx.notify();
    }

    fn show_unlock(&mut self, status: VaultStatus, window: &mut Window, cx: &mut Context<Self>) {
        if self.unlock.is_some() {
            return;
        }
        Prefs::forget_agent(cx);
        self.quay = None;
        self.set_out(Course::Home, Harbor::default(), cx);
        let unlock = cx.new(|cx| UnlockView::new(status, window, cx));
        let subscription = cx.subscribe_in(&unlock, window, |this, _, _: &Unlocked, window, cx| {
            this.show_workspace(window, cx);
        });
        self._unlock_subscription = Some(subscription);
        window.focus(&unlock.focus_handle(cx), cx);
        self.unlock = Some(unlock);
        cx.notify();
    }
}
