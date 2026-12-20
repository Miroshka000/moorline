/// The tables of sealed records. Each has `id`, `updated_at` and `deleted` in the open and `data`
/// sealed by the record cipher (`NULL` once deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Table {
    Hosts,
    Groups,
    Identities,
    /// Key material and passwords of identities, by identity id.
    Secrets,
    Snippets,
    Forwards,
    KnownHosts,
    /// One row: the user's agent permissions.
    AgentSettings,
}

impl Table {
    pub(crate) const ALL: [Table; 8] = [
        Table::Hosts,
        Table::Groups,
        Table::Identities,
        Table::Secrets,
        Table::Snippets,
        Table::Forwards,
        Table::KnownHosts,
        Table::AgentSettings,
    ];

    /// SQL name, also the first part of every record's AAD.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Table::Hosts => "hosts",
            Table::Groups => "groups",
            Table::Identities => "identities",
            Table::Secrets => "secrets",
            Table::Snippets => "snippets",
            Table::Forwards => "forwards",
            Table::KnownHosts => "known_hosts",
            Table::AgentSettings => "agent_settings",
        }
    }
}

/// AAD table name of sealed `meta` values.
pub(crate) const META_TABLE: &str = "meta";
/// AAD table name of audit records.
pub(crate) const AUDIT_TABLE: &str = "audit";
