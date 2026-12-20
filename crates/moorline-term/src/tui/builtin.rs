//! The built-in profiles, compiled in from `profiles/*.toml`.

pub(super) const BUILTIN_PROFILES: [(&str, &str); 8] = [
    ("nano.toml", include_str!("../../profiles/nano.toml")),
    ("vim.toml", include_str!("../../profiles/vim.toml")),
    ("htop.toml", include_str!("../../profiles/htop.toml")),
    ("btop.toml", include_str!("../../profiles/btop.toml")),
    ("top.toml", include_str!("../../profiles/top.toml")),
    ("less.toml", include_str!("../../profiles/less.toml")),
    ("mc.toml", include_str!("../../profiles/mc.toml")),
    ("tmux.toml", include_str!("../../profiles/tmux.toml")),
];
