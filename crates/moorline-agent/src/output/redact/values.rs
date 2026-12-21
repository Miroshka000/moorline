//! Values next to a secret-looking name that are not secrets: references to a secret kept
//! elsewhere, names of files that hold one, and types in code (`password: str`).

/// Name endings that say where a secret is or what it is like, not what it is:
/// `PASSWORD_FILE`, `token_url`, `token_type`, `--password-stdin`.
const PLACE_SUFFIXES: &[&str] = &[
    "file",
    "path",
    "dir",
    "url",
    "uri",
    "endpoint",
    "name",
    "length",
    "ttl",
    "type",
    "stdin",
    "expiry",
    "expiration",
    "expires_at",
    "expires_in",
];

/// Values that mean "nothing here" in env files, YAML and code.
const KEYWORDS: &[&str] = &[
    "~",
    "null",
    "nil",
    "none",
    "true",
    "false",
    "yes",
    "no",
    "on",
    "off",
    "undefined",
];

/// Words of type annotations: `password: str`, `token: Option<String>`, `key: &'static str`.
const TYPE_WORDS: &[&str] = &[
    "str",
    "string",
    "String",
    "bytes",
    "int",
    "bool",
    "char",
    "u8",
    "object",
    "Object",
    "any",
    "Any",
    "unknown",
    "number",
    "None",
    "null",
    "undefined",
    "Optional",
    "Option",
    "Secret",
    "SecretStr",
    "SecretString",
    "SecretBytes",
    "SecretBox",
    "Box",
    "Vec",
    "Cow",
    "Arc",
    "Rc",
    "static",
    "typing",
    "Union",
    "List",
    "list",
    "Dict",
    "dict",
];

/// Characters a type annotation may hold besides its words.
const TYPE_PUNCTUATION: &str = "[]<>|?&' ,.:()";

/// `PASSWORD_FILE`, `token_url`: the name says where the secret is or what kind it is.
pub fn names_a_place(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    PLACE_SUFFIXES.iter().any(|suffix| {
        lower
            .strip_suffix(suffix)
            .is_some_and(|head| head.ends_with(['_', '-', '.']))
    })
}

/// Empty, a keyword (`null`, `false`), a reference (`${DB_PASSWORD}`, `$1`, `{{ .Values.pw }}`,
/// `%(pw)s`) or a placeholder (`<password>`), quoted or not.
pub fn placeholder(value: &str) -> bool {
    let inner = unquote(value).trim();
    inner.is_empty()
        || inner.starts_with(['$', '<', '%'])
        || inner.starts_with("{{")
        || KEYWORDS.iter().any(|k| inner.eq_ignore_ascii_case(k))
}

/// [`placeholder`], or (unquoted) code and YAML structure rather than a value: a type
/// (`str`, `Optional[str]`), a line that goes on (`String,`, `string;`, `str = ""`), a block or
/// flow start (`|`, `>`, `[`, `{`), an anchor, alias or tag (`&a`, `*a`, `!vault`).
pub fn code_or_placeholder(value: &str) -> bool {
    if placeholder(value) {
        return true;
    }
    if value.starts_with(['"', '\'']) {
        return false;
    }
    let value = value.trim();
    value.starts_with(['|', '>', '[', '{', '&', '*', '!'])
        || value.ends_with([',', ';'])
        || value.contains(" = ")
        || is_type(value)
}

fn unquote(value: &str) -> &str {
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// Every word is a type name and nothing else is there but type punctuation.
fn is_type(value: &str) -> bool {
    let only_type_chars = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || TYPE_PUNCTUATION.contains(c));
    let mut words = value
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .peekable();
    only_type_chars && words.peek().is_some() && words.all(|word| TYPE_WORDS.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_references_and_places_are_not_secrets() {
        for value in [
            "str",
            "Optional[str]",
            "&'static str",
            "string | undefined",
            "Option<String>",
            "String,",
            "string;",
            "str = \"\"",
            "|",
            ">-",
            "*default_pw",
            "!vault |",
            "${DB_PASSWORD}",
            "\"${DB_PASSWORD}\"",
            "{{ .Values.password }}",
            "<your-password>",
            "null",
            "~",
            "",
        ] {
            assert!(code_or_placeholder(value), "{value:?}");
        }
        for value in [
            "hunter2",
            "\"hunter2\"",
            "'s3cr3t'",
            "correct horse",
            "aGVsbG8=",
        ] {
            assert!(!code_or_placeholder(value), "{value:?}");
        }
        assert!(names_a_place("POSTGRES_PASSWORD_FILE") && names_a_place("token_url"));
        assert!(!names_a_place("DB_PASSWORD") && !names_a_place("filename_token"));
    }
}
