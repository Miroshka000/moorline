/// Values of the `%` tokens of `ssh_config` the importer expands in `IdentityFile`.
pub(super) struct Tokens<'a> {
    /// `%d`: the local home folder.
    pub(super) home: &'a str,
    /// `%h`: the address (`HostName`).
    pub(super) host: &'a str,
    /// `%n`: the name as given (the alias).
    pub(super) alias: &'a str,
    /// `%p`
    pub(super) port: u16,
    /// `%r`: the remote login.
    pub(super) remote_user: &'a str,
    /// `%u`: the local login.
    pub(super) local_user: &'a str,
}

/// `text` with its tokens expanded; `Err(token)` for the first token it does not know.
pub(super) fn expand(text: &str, tokens: &Tokens<'_>) -> Result<String, char> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('d') => out.push_str(tokens.home),
            Some('h') => out.push_str(tokens.host),
            Some('n') => out.push_str(tokens.alias),
            Some('p') => out.push_str(&tokens.port.to_string()),
            Some('r') => out.push_str(tokens.remote_user),
            Some('u') => out.push_str(tokens.local_user),
            Some(other) => return Err(other),
            None => return Err('%'),
        }
    }
    Ok(out)
}

/// `HostName` knows only `%h` (the name as given) and `%%`.
pub(super) fn expand_host_name(host_name: &str, alias: &str) -> String {
    host_name
        .split("%%")
        .map(|part| part.replace("%h", alias))
        .collect::<Vec<_>>()
        .join("%")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKENS: Tokens<'static> = Tokens {
        home: "/home/me",
        host: "app.internal",
        alias: "app",
        port: 2200,
        remote_user: "deploy",
        local_user: "me",
    };

    #[test]
    fn expands_the_known_tokens() {
        assert_eq!(
            expand("%d/.ssh/%r@%h:%p-%n-%u-100%%", &TOKENS).unwrap(),
            "/home/me/.ssh/deploy@app.internal:2200-app-me-100%"
        );
        assert_eq!(expand("plain", &TOKENS).unwrap(), "plain");
        assert_eq!(expand("%l/key", &TOKENS), Err('l'));
        assert_eq!(expand("key%", &TOKENS), Err('%'));
    }

    #[test]
    fn host_names_expand_h_only() {
        assert_eq!(
            expand_host_name("%h.corp.example", "web"),
            "web.corp.example"
        );
        assert_eq!(expand_host_name("10.0.0.1", "web"), "10.0.0.1");
        assert_eq!(expand_host_name("%%h-%h", "web"), "%h-web");
    }
}
