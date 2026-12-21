use crate::sections::Section;
use crate::workspace::{
    ConnectHost, FocusApprovals, ImportSshConfig, InsertSnippet, LockVault, NewHost,
    NewLocalTerminal, NextAgentMode, OpenAgentSettings, OpenForwards, OpenJournal, OpenKeys,
    OpenKnownHosts, OpenSettings, OpenSftp, OpenSnippets, SplitDown, SplitRight,
    ToggleContextPanel, ToggleSidebar,
};
use gpui::Action;
use moorline_api::ids::HostId;
use moorline_api::model::{Host, Snippet};
use moorline_ui_panels::look::host_address;
use rust_i18n::t;

/// Search words of "Agent settings" besides its label.
const AGENT_SETTINGS_KEYWORDS: [&str; 3] = ["agents", "rules", "permissions"];

/// What the palette lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteScope {
    /// The palette (Ctrl+Shift+K, Cmd+K): hosts, actions, snippets.
    Everything,
    /// Quick connect (Ctrl+Shift+T, Cmd+T): hosts only.
    Hosts,
    /// The same hosts as a page of their own, while no tab is open.
    Start,
}

/// A heading in the palette, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaletteGroup {
    Hosts,
    Actions,
    Snippets,
}

impl PaletteGroup {
    /// The heading's text.
    pub fn title(self) -> String {
        match self {
            Self::Hosts => t!("palette.hosts"),
            Self::Actions => t!("palette.actions"),
            Self::Snippets => t!("palette.snippets"),
        }
        .into_owned()
    }
}

/// One palette row: what it shows and searches, and the action it dispatches.
pub struct PaletteEntry {
    pub group: PaletteGroup,
    pub label: String,
    /// What the row says after the label, in the terminal's font: a host's address, the first
    /// line of a snippet.
    pub detail: Option<String>,
    /// The host the row connects to; it is drawn with its line.
    pub host: Option<HostId>,
    pub keywords: Vec<String>,
    pub action: Box<dyn Action>,
}

/// Rows in display order: hosts by label, then actions, then snippets by name.
pub fn palette_entries(
    hosts: &[Host],
    snippets: &[Snippet],
    scope: PaletteScope,
) -> Vec<PaletteEntry> {
    let mut entries = host_entries(hosts);
    if scope == PaletteScope::Everything {
        entries.extend(page_entries());
        entries.extend(action_entries());
        entries.extend(snippet_entries(snippets));
    }
    entries
}

fn host_entries(hosts: &[Host]) -> Vec<PaletteEntry> {
    let mut sorted: Vec<&Host> = hosts.iter().collect();
    sorted.sort_by_key(|host| (host.label.to_lowercase(), host.id));
    sorted
        .into_iter()
        .map(|host| {
            let mut keywords = vec![
                host.address.clone(),
                host.username.clone(),
                format!("{}@{}", host.username, host.address),
            ];
            keywords.extend(host.tags.iter().cloned());
            PaletteEntry {
                group: PaletteGroup::Hosts,
                label: host.label.clone(),
                detail: Some(host_address(host)),
                host: Some(host.id),
                keywords,
                action: Box::new(ConnectHost { host: host.id }),
            }
        })
        .collect()
}

/// The pages of the left column, a new host and the import: the first commands listed.
fn page_entries() -> Vec<PaletteEntry> {
    let page = |section: Section, action: Box<dyn Action>| PaletteEntry {
        // The page's own name finds it, e.g. "sftp" or "journal".
        keywords: vec![section.key().to_owned()],
        ..command(t!("actions.open_page", page = section.title()), action)
    };
    vec![
        command(t!("actions.new_host"), Box::new(NewHost)),
        command(t!("actions.import_ssh_config"), Box::new(ImportSshConfig)),
        page(Section::Sftp, Box::new(OpenSftp)),
        page(Section::Keys, Box::new(OpenKeys)),
        page(Section::Forwards, Box::new(OpenForwards)),
        page(Section::Snippets, Box::new(OpenSnippets)),
        page(Section::KnownHosts, Box::new(OpenKnownHosts)),
        page(Section::Journal, Box::new(OpenJournal)),
    ]
}

/// A command row without extra search words.
fn command(label: std::borrow::Cow<'_, str>, action: Box<dyn Action>) -> PaletteEntry {
    PaletteEntry {
        group: PaletteGroup::Actions,
        label: label.into_owned(),
        detail: None,
        host: None,
        keywords: Vec::new(),
        action,
    }
}

fn action_entries() -> Vec<PaletteEntry> {
    let action = command;
    vec![
        action(t!("actions.new_local_terminal"), Box::new(NewLocalTerminal)),
        action(t!("actions.split_right"), Box::new(SplitRight)),
        action(t!("actions.split_down"), Box::new(SplitDown)),
        action(t!("actions.next_agent_mode"), Box::new(NextAgentMode)),
        action(t!("actions.focus_approvals"), Box::new(FocusApprovals)),
        action(t!("actions.open_settings"), Box::new(OpenSettings)),
        PaletteEntry {
            // English words find it in every language.
            keywords: AGENT_SETTINGS_KEYWORDS.map(str::to_owned).to_vec(),
            ..action(t!("actions.agent_settings"), Box::new(OpenAgentSettings))
        },
        action(t!("actions.toggle_sidebar"), Box::new(ToggleSidebar)),
        action(
            t!("actions.toggle_context_panel"),
            Box::new(ToggleContextPanel),
        ),
        action(t!("actions.lock_vault"), Box::new(LockVault)),
        #[cfg(feature = "fake")]
        action(
            t!("actions.demo_agent_requests"),
            Box::new(crate::workspace::DemoAgentRequests),
        ),
    ]
}

fn snippet_entries(snippets: &[Snippet]) -> Vec<PaletteEntry> {
    let mut sorted: Vec<&Snippet> = snippets.iter().collect();
    sorted.sort_by_key(|snippet| (snippet.name.to_lowercase(), snippet.id));
    sorted
        .into_iter()
        .map(|snippet| {
            let mut keywords = vec![snippet.description.clone(), snippet.body.clone()];
            keywords.extend(snippet.tags.iter().cloned());
            PaletteEntry {
                group: PaletteGroup::Snippets,
                label: snippet.name.clone(),
                detail: snippet.body.lines().next().map(str::to_owned),
                host: None,
                keywords,
                action: Box::new(InsertSnippet {
                    snippet: snippet.id,
                }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::Fixtures;

    fn groups(entries: &[PaletteEntry]) -> Vec<PaletteGroup> {
        let mut groups: Vec<PaletteGroup> = entries.iter().map(|e| e.group).collect();
        groups.dedup();
        groups
    }

    #[test]
    fn everything_lists_hosts_then_actions_then_snippets() {
        let fixtures = Fixtures::demo();
        let entries = palette_entries(
            &fixtures.hosts,
            &fixtures.snippets,
            PaletteScope::Everything,
        );
        assert_eq!(
            groups(&entries),
            [
                PaletteGroup::Hosts,
                PaletteGroup::Actions,
                PaletteGroup::Snippets
            ]
        );
        let hosts: Vec<&str> = entries
            .iter()
            .filter(|e| e.group == PaletteGroup::Hosts)
            .map(|e| e.label.as_str())
            .collect();
        assert_eq!(
            hosts,
            ["backup", "bastion", "db-1", "staging", "web-1", "web-2"]
        );
    }

    #[test]
    fn every_page_of_the_column_is_a_command() {
        let entries = palette_entries(&[], &[], PaletteScope::Everything);
        for action in [
            Box::new(OpenSftp) as Box<dyn Action>,
            Box::new(OpenKeys),
            Box::new(OpenForwards),
            Box::new(OpenSnippets),
            Box::new(OpenKnownHosts),
            Box::new(OpenJournal),
            Box::new(NewHost),
            Box::new(ImportSshConfig),
        ] {
            assert!(
                entries.iter().any(|e| e.action.partial_eq(action.as_ref())),
                "{} is in the palette",
                action.name()
            );
        }
    }

    #[test]
    fn quick_connect_lists_only_hosts() {
        let fixtures = Fixtures::demo();
        let entries = palette_entries(&fixtures.hosts, &fixtures.snippets, PaletteScope::Hosts);
        assert_eq!(groups(&entries), [PaletteGroup::Hosts]);
        assert!(
            entries
                .iter()
                .all(|e| e.action.as_any().is::<ConnectHost>())
        );
    }

    #[test]
    fn hosts_are_found_by_address_and_user() {
        let fixtures = Fixtures::demo();
        let entries = palette_entries(&fixtures.hosts, &[], PaletteScope::Hosts);
        let web = entries.iter().find(|e| e.label == "web-1");
        let keywords = web.map(|e| e.keywords.clone()).unwrap_or_default();
        assert!(keywords.contains(&"10.0.1.11".to_owned()));
        assert!(keywords.contains(&"deploy@10.0.1.11".to_owned()));
    }

    #[test]
    fn a_host_shows_its_address_and_a_snippet_its_first_line() {
        let fixtures = Fixtures::demo();
        let entries = palette_entries(
            &fixtures.hosts,
            &fixtures.snippets,
            PaletteScope::Everything,
        );
        let detail = |label: &str| {
            let entry = entries.iter().find(|entry| entry.label == label);
            entry.and_then(|entry| entry.detail.clone())
        };
        assert_eq!(detail("web-1").as_deref(), Some("deploy@10.0.1.11"));
        assert_eq!(
            detail("Restart nginx").as_deref(),
            Some("sudo systemctl restart nginx")
        );
    }
}
