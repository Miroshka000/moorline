//! The gallery's command line: which page, theme and language to start with, or the tour.

use crate::pages::Page;
use gpui_component::ThemeMode;

/// What the window starts with.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub page: Page,
    /// `None` keeps the theme gpui-component starts with.
    pub theme: Option<ThemeMode>,
    pub lang: &'static str,
    /// Show every page in both themes, then quit.
    pub tour: bool,
}

impl Options {
    /// `--page <name>`, `--theme light|dark`, `--lang en|ru`, `--tour`.
    pub fn from_args(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut options = Options {
            page: Page::Sftp,
            theme: None,
            lang: "en",
            tour: false,
        };
        while let Some(arg) = args.next() {
            let mut value = || args.next().unwrap_or_default();
            match arg.as_str() {
                "--tour" => options.tour = true,
                "--page" => options.page = page(&value())?,
                "--theme" => options.theme = Some(theme(&value())?),
                "--lang" => options.lang = lang(&value())?,
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        Ok(options)
    }
}

fn page(slug: &str) -> Result<Page, String> {
    Page::from_slug(slug).ok_or_else(|| {
        let known: Vec<&str> = Page::ALL.iter().map(|page| page.slug()).collect();
        format!("--page {slug:?}: one of {}", known.join(", "))
    })
}

fn theme(name: &str) -> Result<ThemeMode, String> {
    match name {
        "light" => Ok(ThemeMode::Light),
        "dark" => Ok(ThemeMode::Dark),
        other => Err(format!("--theme {other:?}: light or dark")),
    }
}

fn lang(name: &str) -> Result<&'static str, String> {
    match name {
        "en" => Ok("en"),
        "ru" => Ok("ru"),
        other => Err(format!("--lang {other:?}: en or ru")),
    }
}
