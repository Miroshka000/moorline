pub use gpui_kit_assets::IconName;

// The icons of the panels that gpui-kit-assets' default bundle, which covers the components,
// does not have. The app serves them next to its own.
gpui_kit_assets::icon_assets!(
    pub PanelIcons,
    [
        FolderPlus,
        Pencil,
        Pin,
        PinOff,
        Square,
        Trash,
        Upload
    ]
);

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AssetSource as _;

    #[test]
    fn every_icon_of_the_panels_loads() {
        for icon in [
            IconName::Square,
            IconName::Check,
            IconName::FolderPlus,
            IconName::Pencil,
            IconName::Pin,
            IconName::PinOff,
            IconName::Search,
            IconName::Trash,
            IconName::Upload,
            IconName::ArrowUp,
            IconName::RefreshCw,
            IconName::Eye,
            IconName::EyeOff,
            IconName::Play,
            IconName::Pause,
            IconName::RotateCw,
            IconName::FileText,
            IconName::Copy,
            IconName::Close,
        ] {
            let path = icon.path();
            let own = PanelIcons.load(&path).ok().flatten();
            let bundled = gpui_kit_assets::Assets.load(&path).ok().flatten();
            assert!(own.or(bundled).is_some_and(|svg| !svg.is_empty()), "{path}");
        }
    }
}
