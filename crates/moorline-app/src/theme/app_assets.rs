use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

// The column's page icons: not in gpui-kit-assets' default bundle, which covers the components.
gpui_kit_assets::icon_assets!(
    PageIcons,
    [
        Folders,
        KeyRound,
        ArrowLeftRight,
        CodeXml,
        ShieldCheck,
        ScrollText
    ]
);

/// The app's assets: the icons of the left column's pages, then the component bundle.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = PageIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(PageIcons.list(path)?);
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
        let settings = gpui_component::IconName::Settings;
        let path = gpui_kit_assets::IconNamed::path(settings);
        assert!(AppAssets.load(&path).ok().flatten().is_some(), "{path}");
    }
}
