use gpui::{AssetSource, Result, SharedString};
use moorline_ui_panels::look::PanelIcons;
use std::borrow::Cow;

// The icons of the left column that gpui-kit-assets' default bundle, which covers the
// components, does not have.
gpui_kit_assets::icon_assets!(
    ColumnIcons,
    [
        Folders,
        KeyRound,
        ArrowLeftRight,
        CodeXml,
        ShieldCheck,
        ScrollText,
        Tag
    ]
);

/// The app's assets: the icons of the left column and of the panels, then the component bundle.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        for own in [ColumnIcons.load(path)?, PanelIcons.load(path)?] {
            if own.is_some() {
                return Ok(own);
            }
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(ColumnIcons.list(path)?);
        paths.extend(PanelIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::Section;

    #[test]
    fn every_page_icon_and_the_component_icons_load() {
        for section in Section::ALL {
            let path = section.icon().path();
            let loaded = AppAssets.load(&path).ok().flatten();
            assert!(loaded.is_some_and(|svg| !svg.is_empty()), "{path}");
        }
        for path in [
            gpui_kit_assets::IconName::Tag.path(),
            gpui_kit_assets::IconName::Pencil.path(),
            gpui_kit_assets::IconName::Settings.path(),
        ] {
            assert!(AppAssets.load(&path).ok().flatten().is_some(), "{path}");
        }
    }
}
