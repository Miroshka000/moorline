use gpui::{App, Hsla};
use gpui_component::{ActiveTheme as _, Colorize as _};
use moorline_api::model::Host;

/// The port that goes without saying.
const SSH_PORT: u16 = 22;

/// `#rrggbb` as a color, the way hosts and settings keep one; anything else is `None`.
pub fn parse_color(text: &str) -> Option<Hsla> {
    let text = text.trim();
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Hsla::parse_hex(text).ok()
}

/// The host's own color (`#rrggbb` from its appearance), or the theme's muted color.
pub fn host_color(host: &Host, cx: &App) -> Hsla {
    host.appearance
        .color
        .as_deref()
        .and_then(parse_color)
        .unwrap_or(cx.theme().muted_foreground)
}

/// `deploy@10.0.1.11`, with the port when it is not 22.
pub fn host_address(host: &Host) -> String {
    let user = if host.username.is_empty() {
        String::new()
    } else {
        format!("{}@", host.username)
    };
    let port = if host.port == SSH_PORT {
        String::new()
    } else {
        format!(":{}", host.port)
    };
    format!("{user}{}{port}", host.address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::Fixtures;

    #[test]
    fn only_six_digit_hex_is_a_color() {
        assert!(parse_color("#2563eb").is_some());
        assert!(parse_color(" #16A34A ").is_some());
        for bad in ["2563eb", "#2563e", "#2563ebff", "#zz63eb", "blue", ""] {
            assert!(parse_color(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_address_names_the_port_only_when_it_is_unusual() {
        let hosts = Fixtures::demo().hosts;
        let address = |label: &str| {
            let host = hosts.iter().find(|host| host.label == label);
            host_address(host.expect("a demo host"))
        };
        assert_eq!(address("web-1"), "deploy@10.0.1.11");
        assert_eq!(address("staging"), "deploy@staging.example.net:2222");
    }
}
