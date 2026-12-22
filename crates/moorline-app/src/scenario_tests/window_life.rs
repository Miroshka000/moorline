//! The window around its work: OS notifications, timeouts, locking and the look.

use super::*;
use crate::prefs::Prefs;
use crate::workspace::{LockVault, OpenSettings};
use moorline_api::KError;
use moorline_api::secret::Secret;
use moorline_api::settings::{Density, ThemeMode};
use moorline_api::store::VaultStatus;
use moorline_testkit::FAKE_MASTER_PASSWORD;

#[gpui::test]
fn a_request_while_the_window_is_in_the_background_notifies_the_os(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    cx.deactivate_window();
    let waiting = app.ask("web-2", "date", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1, "one OS notification per request");
    assert!(shown[0].title.contains("claude-code"), "{}", shown[0].title);
    assert!(
        shown[0].actions.is_empty(),
        "answers are given in the window only"
    );
    assert!(click_after_reading(cx, "approval-deny-0"));
    let refused = app.runtime.block_on(waiting).ok();
    assert!(
        matches!(refused, Some(Err(KError::UserDenied))),
        "{refused:?}"
    );
}

#[gpui::test]
fn an_unanswered_request_leaves_the_feed_when_it_times_out(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let hosts = app.fake.core.hosts.clone();
    let shortened = app.runtime.block_on(async move {
        let mut settings = hosts.agent_settings().await?;
        settings.approval_timeout_secs = 1;
        hosts.set_agent_settings(settings).await
    });
    assert!(shortened.is_ok());
    let feed = app.feed(cx);
    let waiting = app.ask("web-2", "date", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    assert!(
        settle(cx, |cx| pending(&feed, cx) == 0),
        "the timed-out request is withdrawn from the feed"
    );
    let result = app.runtime.block_on(waiting).ok();
    assert!(
        matches!(result, Some(Err(KError::ApprovalTimeout { .. }))),
        "{result:?}"
    );
}

#[gpui::test]
fn locking_shows_the_unlock_screen_and_unlocking_brings_the_tabs_back(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let workspace = app
        .workspace(cx)
        .expect("an open vault starts on the workspace");
    assert!(click(cx, "sidebar-host-web-1"));
    let live =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(ShellState::Running);
    assert!(settle(cx, live));
    cx.simulate_keystrokes(keys_of::<LockVault>());
    let locked =
        |cx: &mut VisualTestContext| cx.read(|cx| app.shell.read(cx).unlock_view().is_some());
    assert!(
        settle(cx, locked),
        "the unlock screen replaces the workspace"
    );
    assert_eq!(app.fake.core.vault.status(), VaultStatus::Locked);
    assert!(
        cx.read(|cx| Prefs::agent(cx).is_none()),
        "agent permissions are forgotten"
    );
    let unlock = cx
        .read(|cx| app.shell.read(cx).unlock_view().cloned())
        .expect("the unlock screen");
    assert!(!cx.read(|cx| unlock.read(cx).is_creating()));

    assert!(click(cx, "unlock-password"));
    cx.simulate_input("not the password");
    assert!(click(cx, "unlock-submit"));
    let refused = |cx: &mut VisualTestContext| cx.read(|cx| unlock.read(cx).error().is_some());
    assert!(settle(cx, refused), "a wrong password is refused");
    assert_eq!(app.fake.core.vault.status(), VaultStatus::Locked);

    assert!(click(cx, "unlock-password"));
    cx.simulate_input(FAKE_MASTER_PASSWORD);
    cx.simulate_keystrokes("enter");
    let unlocked =
        |cx: &mut VisualTestContext| cx.read(|cx| app.shell.read(cx).unlock_view().is_none());
    assert!(settle(cx, unlocked), "Enter unlocks");
    assert_eq!(
        cx.read(|cx| workspace.read(cx).tabs().len()),
        1,
        "the open tab survived the lock"
    );
    assert!(settle(cx, live), "and its session too");
}

#[gpui::test]
fn appearance_and_language_follow_the_settings(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    cx.update(|_, cx| {
        Prefs::update_settings(cx, |s| {
            s.theme = ThemeMode::Dark;
            s.accent = Some("#16a34a".to_owned());
            s.density = Density::Compact;
            s.language = Some("ru".to_owned());
        });
    });
    frame(cx);
    let (dark, primary, font_size) = cx.read(|cx| {
        let theme = gpui_component::Theme::global(cx);
        (theme.is_dark(), theme.primary, theme.font_size)
    });
    assert!(dark);
    assert_eq!(Some(primary), crate::theme::parse_accent("#16a34a"));
    assert_eq!(font_size, crate::theme::density_font_size(Density::Compact));
    assert_eq!(&*rust_i18n::locale(), "ru");
    let saved =
        |_: &mut VisualTestContext| app.fake.core.settings.get().language.as_deref() == Some("ru");
    assert!(settle(cx, saved), "saved to settings.toml");
    cx.update(|_, cx| Prefs::update_settings(cx, |s| s.language = Some("en".to_owned())));
    assert_eq!(&*rust_i18n::locale(), "en");
}

#[cfg(feature = "fake")]
#[gpui::test]
fn the_demo_command_shows_both_kinds_of_requests(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    cx.dispatch_action(crate::workspace::DemoAgentRequests);
    assert!(settle(cx, |cx| pending(&feed, cx) == 2));
    let grantable: Vec<bool> = cx.read(|cx| {
        feed.read(cx)
            .pending()
            .iter()
            .map(|request| request.grantable)
            .collect()
    });
    assert!(
        grantable.contains(&true) && grantable.contains(&false),
        "{grantable:?}"
    );
    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(settle(cx, |cx| pending(&feed, cx) == 0));
}

/// TUI profiles with one skipped user file, as `moorline-term` reports it.
struct ProfilesWithAProblem;

impl moorline_api::term::TuiProfiles for ProfilesWithAProblem {
    fn active_profile(
        &self,
        _: Option<&str>,
        _: &str,
        _: bool,
    ) -> Option<moorline_api::term::TuiProfile> {
        None
    }

    fn encode_button(
        &self,
        _: &dyn moorline_api::term::TerminalModel,
        _: &moorline_api::term::TuiButton,
    ) -> KResult<moorline_api::term::Outbound> {
        Ok(Vec::new())
    }

    fn problems(&self) -> Vec<String> {
        vec!["tui-profiles/broken.toml: expected `=`".to_owned()]
    }
}

#[gpui::test]
fn the_keyboard_works_while_there_are_no_hosts(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let hosts = app.fake.core.hosts.clone();
    let emptied = app.runtime.block_on(async move {
        for host in hosts.hosts().await? {
            hosts.delete_host(host.id).await?;
        }
        KResult::Ok(())
    });
    assert!(emptied.is_ok());
    let welcome = |cx: &mut VisualTestContext| cx.debug_bounds("workspace-new-host").is_some();
    assert!(
        settle(cx, welcome),
        "without hosts, the way to the first one"
    );
    // Nothing was clicked: the keyboard has only the focus the window started with.
    cx.simulate_keystrokes(keys_of::<OpenSettings>());
    let settings = |cx: &mut VisualTestContext| cx.debug_bounds("settings-look").is_some();
    assert!(settle(cx, settings), "the shortcut reaches the workspace");
}

#[gpui::test]
fn the_settings_name_a_skipped_tui_profile_file(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    cx.update(|_, cx| {
        cx.global_mut::<Services>().core.tui_profiles = Arc::new(ProfilesWithAProblem);
    });
    cx.dispatch_action(OpenSettings);
    let shown = |cx: &mut VisualTestContext| cx.debug_bounds("tui-profile-problem-0").is_some();
    assert!(settle(cx, shown), "Settings → Appearance names the file");
}

#[gpui::test]
fn a_lock_lost_in_a_bus_overflow_still_hides_the_workspace(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    assert!(app.workspace(cx).is_some());
    // The vault locks, but its VaultLocked is among the events the bus dropped.
    let locked = FakeCore::builder().vault(VaultStart::Locked).build();
    let hub = cx.update(|_, cx| {
        let services = cx.global_mut::<Services>();
        services.core.vault = locked.core.vault.clone();
        services.events.clone()
    });
    cx.update(|_, cx| hub.update(cx, |_, cx| cx.emit(crate::services::HubEvent::Resync)));
    let unlock_shown =
        |cx: &mut VisualTestContext| cx.read(|cx| app.shell.read(cx).unlock_view().is_some());
    assert!(
        settle(cx, unlock_shown),
        "the unlock screen covers the workspace"
    );
}

#[gpui::test]
fn locking_a_remembered_vault_asks_for_the_password(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let vault = app.fake.core.vault.clone();
    app.runtime
        .block_on(vault.unlock(Secret::new(FAKE_MASTER_PASSWORD.to_owned()), true))
        .expect("the key is remembered on this device");
    cx.dispatch_action(LockVault);
    let locked =
        |cx: &mut VisualTestContext| cx.read(|cx| app.shell.read(cx).unlock_view().is_some());
    assert!(settle(cx, locked), "the unlock screen shows");
    read_for_a_moment(cx);
    assert_eq!(
        app.fake.core.vault.status(),
        VaultStatus::Locked,
        "the remembered key does not undo the lock"
    );
    assert!(cx.read(|cx| app.shell.read(cx).unlock_view().is_some()));
}
