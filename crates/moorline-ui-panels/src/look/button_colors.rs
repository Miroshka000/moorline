use gpui::{App, Hsla, transparent_white};
use gpui_component::button::ButtonVariant;
use gpui_component::{ActiveTheme as _, Colorize as _};

/// How strong the tint of an outlined button is at rest, under the pointer and pressed.
const TINTS: [f32; 3] = [0.1, 0.18, 0.3];

/// The colors of a button in its three states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ButtonColors {
    pub rest: Hsla,
    pub warm: Hsla,
    pub pressed: Hsla,
    pub ink: Hsla,
    /// The line around it, where it has one.
    pub edge: Option<Hsla>,
    /// The line around it while it has the keyboard.
    pub ring: Hsla,
}

impl ButtonColors {
    pub fn of(variant: ButtonVariant, outline: bool, cx: &App) -> Self {
        let theme = cx.theme();
        let ring = theme.ring;
        let full = |rest, warm, pressed, ink: Hsla| Self {
            rest,
            warm,
            pressed,
            ink,
            edge: None,
            // On a full color the ring of the theme cannot be told from the button.
            ring: ink.opacity(0.7),
        };
        match variant {
            ButtonVariant::Danger if outline => Self::tinted(theme.danger),
            ButtonVariant::Primary if outline => Self::tinted(theme.link),
            ButtonVariant::Primary => full(
                theme.button_primary,
                theme.button_primary_hover,
                theme.button_primary_active,
                theme.button_primary_foreground,
            ),
            ButtonVariant::Danger => full(
                theme.button_danger,
                theme.button_danger_hover,
                theme.button_danger_active,
                theme.button_danger_foreground,
            ),
            ButtonVariant::Ghost | ButtonVariant::Text | ButtonVariant::Link => Self {
                rest: theme.button_secondary_hover.opacity(0.),
                warm: theme.button_secondary,
                pressed: theme.button_secondary_active,
                ink: theme.secondary_foreground,
                edge: None,
                ring,
            },
            _ => Self {
                ring,
                ..full(
                    theme.button_secondary,
                    theme.button_secondary_hover,
                    theme.button_secondary_active,
                    theme.button_secondary_foreground,
                )
            },
        }
    }

    /// Tinted glass: the color itself is on the words and, thinner, on the edge.
    fn tinted(color: Hsla) -> Self {
        let [rest, warm, pressed] = TINTS.map(|tint| color.opacity(tint));
        Self {
            rest,
            warm,
            pressed,
            ink: color,
            edge: Some(color.mix_oklab(transparent_white(), 0.4)),
            ring: color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use gpui::TestAppContext;

    #[gpui::test]
    fn every_state_of_a_button_looks_different(cx: &mut TestAppContext) {
        test_support::init(cx);
        cx.update(|cx| {
            for (variant, outline) in [
                (ButtonVariant::Primary, false),
                (ButtonVariant::Ghost, false),
                (ButtonVariant::Danger, true),
            ] {
                let colors = ButtonColors::of(variant, outline, cx);
                assert_ne!(colors.rest, colors.warm, "{variant:?}");
                assert_ne!(colors.warm, colors.pressed, "{variant:?}");
            }
        });
    }
}
