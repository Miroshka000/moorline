use gpui::{App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::select::SelectItem;

/// Parts of the names monospace fonts go by.
const MONOSPACE_NAMES: [&str; 16] = [
    "mono",
    "code",
    "consol",
    "courier",
    "terminal",
    "fixedsys",
    "typewriter",
    "iosevka",
    "hack",
    "menlo",
    "monaco",
    "pragmata",
    "nerd font",
    "proggy",
    "comic shanns",
    "input",
];
/// "Monotype Corsiva" is anything but monospace.
const FOUNDRY: &str = "monotype";
/// Fonts of signs instead of letters: their own names cannot be read in them.
const SIGN_FONTS: [&str; 7] = [
    "symbol",
    "wingdings",
    "webdings",
    "marlett",
    "mdl2",
    "icons",
    "emoji",
];

/// An installed font in the list, its name written in itself.
#[derive(Debug, Clone, PartialEq)]
pub struct FontChoice {
    /// Empty for the system's own font.
    pub family: SharedString,
    title: SharedString,
}

impl FontChoice {
    /// The font called `family`.
    pub fn named(family: impl Into<SharedString>) -> Self {
        let family = family.into();
        Self {
            title: family.clone(),
            family,
        }
    }

    /// The system's own font, called `title`.
    pub fn system(title: impl Into<SharedString>) -> Self {
        Self {
            family: SharedString::default(),
            title: title.into(),
        }
    }
}

impl SelectItem for FontChoice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let name = div().child(self.title.clone());
        let family = self.family.to_lowercase();
        let has_letters = !SIGN_FONTS.iter().any(|sign| family.contains(sign));
        if !family.is_empty() && has_letters {
            name.font_family(self.family.clone())
        } else {
            name
        }
    }

    fn value(&self) -> &SharedString {
        &self.family
    }
}

/// `families` with the ones that look monospace by their names first: a terminal needs one, and
/// measuring every installed font would load them all.
pub fn monospace_first(families: Vec<String>) -> Vec<String> {
    let (mut mono, other): (Vec<String>, Vec<String>) =
        families.into_iter().partition(|name| is_monospace(name));
    mono.extend(other);
    mono
}

fn is_monospace(family: &str) -> bool {
    let name = family.to_lowercase();
    !name.contains(FOUNDRY) && MONOSPACE_NAMES.iter().any(|part| name.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monospace_fonts_come_first_and_nothing_is_lost() {
        let names = [
            "Arial",
            "Cascadia Mono",
            "Monotype Corsiva",
            "Consolas",
            "Segoe UI",
        ];
        let sorted = monospace_first(names.map(str::to_owned).to_vec());
        assert_eq!(
            sorted,
            [
                "Cascadia Mono",
                "Consolas",
                "Arial",
                "Monotype Corsiva",
                "Segoe UI"
            ]
        );
    }
}
