use gpui::{App, SharedString, font};

/// Monospace families to use, in order, when the one from the settings is not installed.
const MONO_FALLBACKS: &[&str] = if cfg!(target_os = "windows") {
    &["Cascadia Mono", "Cascadia Code", "Consolas"]
} else if cfg!(target_os = "macos") {
    &["SF Mono", "Menlo", "Monaco"]
} else {
    &[
        "Noto Sans Mono",
        "DejaVu Sans Mono",
        "Liberation Mono",
        "Ubuntu Mono",
    ]
};
/// Cuts of the system font drawn for interface sizes. Windows 11 ships one next to Segoe UI,
/// which is what the system font resolves to there.
const UI_CUTS: &[&str] = if cfg!(target_os = "windows") {
    &["Segoe UI Variable Text"]
} else {
    &[]
};
/// A family nobody has: what it resolves to is gpui's stand-in for a missing one.
const MISSING: &str = "moorline-font-that-is-not-installed";

/// The terminal's family: the one from the settings, or the first installed monospace family
/// when that is missing. gpui's own stand-in is the proportional interface font, which breaks
/// the grid.
pub fn mono_family(wanted: &str, cx: &App) -> SharedString {
    let wanted = wanted.trim();
    std::iter::once(wanted)
        .chain(MONO_FALLBACKS.iter().copied())
        .find(|family| is_installed(family, cx))
        .unwrap_or(wanted)
        .to_owned()
        .into()
}

/// The interface family: the one from the settings, else the system font's cut for interfaces,
/// else `None` for the system font as it is.
pub fn ui_family(chosen: Option<&str>, cx: &App) -> Option<SharedString> {
    chosen
        .map(str::trim)
        .filter(|family| !family.is_empty())
        .or_else(|| UI_CUTS.iter().copied().find(|cut| is_installed(cut, cx)))
        .map(|family| family.to_owned().into())
}

/// Whether the machine has `family`. Asks for one font instead of listing them all, which takes
/// a third of a second on some desktops.
fn is_installed(family: &str, cx: &App) -> bool {
    let fonts = cx.text_system();
    let resolve = |family: &str| fonts.resolve_font(&font(family.to_owned()));
    !family.is_empty() && resolve(family) != resolve(MISSING)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    /// The test platform draws every family with one stub font, so none counts as installed.
    #[gpui::test]
    fn without_any_known_family_the_wanted_one_stays(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(mono_family(" JetBrains Mono ", cx), "JetBrains Mono");
            assert_eq!(ui_family(None, cx), None, "the system font as it is");
            assert_eq!(ui_family(Some("  "), cx), None);
            assert_eq!(ui_family(Some("Inter"), cx), Some("Inter".into()));
        });
    }
}
