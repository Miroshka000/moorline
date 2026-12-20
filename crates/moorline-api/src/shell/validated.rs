//! Strings that passed a check. They deserialize only when valid (`serde(try_from)`), so a
//! request with a bad unit, image or path never reaches a tool, and code that builds a command
//! can take these types instead of `&str` and trust them.

use super::checks;
use crate::{KError, KResult};
use std::fmt;

macro_rules! validated_string {
    ($(#[$doc:meta])* $name:ident, $check:path, $schema_description:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[derive(::serde::Serialize, ::serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Check `value` and wrap it.
            pub fn new(value: impl Into<String>) -> KResult<Self> {
                let value = value.into();
                $check(&value)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = KError;

            fn try_from(value: String) -> KResult<Self> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl ::schemars::JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }

            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut ::schemars::SchemaGenerator) -> ::schemars::Schema {
                ::schemars::json_schema!({
                    "type": "string",
                    "description": $schema_description,
                })
            }
        }
    };
}

validated_string!(
    /// A systemd unit name.
    SystemdUnit,
    checks::systemd_unit,
    "systemd unit, e.g. nginx.service"
);
validated_string!(
    /// A docker container name or id, or a compose service name.
    DockerName,
    checks::docker_name,
    "container or compose service name"
);
validated_string!(
    /// A docker image reference.
    ImageRef,
    checks::image_ref,
    "image, e.g. ghcr.io/org/app:1.2"
);
validated_string!(
    /// An environment variable name.
    EnvName,
    checks::env_name,
    "environment variable name"
);
validated_string!(
    /// How far back logs go.
    Since,
    checks::since,
    "30m, 2h, 1d, 2026-12-20, 2026-12-20 14:05 or RFC 3339"
);
validated_string!(
    /// An absolute path on a host, on one line.
    RemotePath,
    checks::remote_path,
    "absolute path on the host"
);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn invalid_values_do_not_deserialize() {
        let unit: Result<SystemdUnit, _> = serde_json::from_value(json!("nginx; reboot"));
        assert!(unit.is_err());
        let path: Result<RemotePath, _> = serde_json::from_value(json!("relative/x"));
        assert!(path.is_err());
        let ok: SystemdUnit = serde_json::from_value(json!("nginx.service")).unwrap();
        assert_eq!(ok.as_str(), "nginx.service");
        assert_eq!(serde_json::to_value(&ok).unwrap(), json!("nginx.service"));
    }

    #[test]
    fn schema_is_a_plain_described_string() {
        let schema = schemars::schema_for!(ImageRef).to_value();
        assert_eq!(schema["type"], "string");
        assert!(
            schema["description"]
                .as_str()
                .is_some_and(|d| !d.is_empty())
        );
    }
}
