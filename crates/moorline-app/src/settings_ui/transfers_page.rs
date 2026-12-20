use crate::prefs::Prefs;
use gpui_component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use moorline_api::settings::{MAX_TRANSFER_CONNECTIONS_PER_HOST, MAX_TRANSFER_PARALLEL_FILES};
use rust_i18n::t;

/// Files at once and connections per host (`settings.toml`).
pub fn transfers_page() -> SettingPage {
    SettingPage::new(t!("settings.transfers").into_owned()).group(
        SettingGroup::new()
            .item(
                SettingItem::new(
                    t!("settings.parallel_files").into_owned(),
                    SettingField::number_input(
                        range(MAX_TRANSFER_PARALLEL_FILES),
                        |cx| f64::from(Prefs::settings(cx).parallel_files()),
                        |files, cx| {
                            let files = clamp_count(files, MAX_TRANSFER_PARALLEL_FILES);
                            Prefs::update_settings(cx, move |s| s.transfer_parallel_files = files);
                        },
                    ),
                )
                .description(t!("settings.parallel_files_hint").into_owned()),
            )
            .item(
                SettingItem::new(
                    t!("settings.connections_per_host").into_owned(),
                    SettingField::number_input(
                        range(MAX_TRANSFER_CONNECTIONS_PER_HOST),
                        |cx| f64::from(Prefs::settings(cx).connections_per_host()),
                        |connections, cx| {
                            let connections =
                                clamp_count(connections, MAX_TRANSFER_CONNECTIONS_PER_HOST);
                            Prefs::update_settings(cx, move |s| {
                                s.transfer_connections_per_host = connections;
                            });
                        },
                    ),
                )
                .description(t!("settings.connections_per_host_hint").into_owned()),
            ),
    )
}

fn range(max: u32) -> NumberFieldOptions {
    NumberFieldOptions {
        min: 1.,
        max: f64::from(max),
        step: 1.,
    }
}

/// A field's number as a count in `1..=max`.
pub fn clamp_count(value: f64, max: u32) -> u32 {
    if value.is_nan() {
        return 1;
    }
    value.round().clamp(1., f64::from(max)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_stay_within_their_limits() {
        assert_eq!(clamp_count(0., 10), 1);
        assert_eq!(clamp_count(4.4, 10), 4);
        assert_eq!(clamp_count(99., 8), 8);
        assert_eq!(clamp_count(f64::NAN, 8), 1);
    }
}
