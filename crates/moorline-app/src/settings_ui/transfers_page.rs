use super::{NumberField, setting};
use crate::prefs::Prefs;
use gpui::{App, AppContext as _, Context, Entity, ParentElement as _, Window};
use moorline_api::settings::{MAX_TRANSFER_CONNECTIONS_PER_HOST, MAX_TRANSFER_PARALLEL_FILES};
use moorline_ui_panels::look::Section;
use rust_i18n::t;

/// Files at once and connections per host (`settings.toml`).
pub struct TransferFields {
    files: Entity<NumberField>,
    connections: Entity<NumberField>,
}

impl TransferFields {
    /// The two numbers.
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        Self {
            files: cx.new(|cx| {
                let change = |files: u32, cx: &mut App| {
                    Prefs::update_settings(cx, move |s| s.transfer_parallel_files = files);
                };
                NumberField::new(1..=MAX_TRANSFER_PARALLEL_FILES, 1, change, window, cx)
            }),
            connections: cx.new(|cx| {
                let change = |connections: u32, cx: &mut App| {
                    Prefs::update_settings(cx, move |s| {
                        s.transfer_connections_per_host = connections;
                    });
                };
                NumberField::new(1..=MAX_TRANSFER_CONNECTIONS_PER_HOST, 1, change, window, cx)
            }),
        }
    }

    /// Shows the stored values.
    pub fn sync(&self, window: &mut Window, cx: &mut App) {
        let settings = Prefs::settings(cx);
        let (files, connections) = (settings.parallel_files(), settings.connections_per_host());
        self.files
            .update(cx, |field, cx| field.show(files, window, cx));
        self.connections
            .update(cx, |field, cx| field.show(connections, window, cx));
    }

    /// The page.
    pub fn sections(&self, cx: &App) -> Vec<Section> {
        let files = setting(
            t!("settings.parallel_files").into_owned(),
            self.files.clone(),
            Some(t!("settings.parallel_files_hint").into_owned()),
            cx,
        );
        let connections = setting(
            t!("settings.connections_per_host").into_owned(),
            self.connections.clone(),
            Some(t!("settings.connections_per_host_hint").into_owned()),
            cx,
        );
        let section = Section::new(t!("settings.transfers").into_owned());
        vec![section.child(files).child(connections)]
    }
}
