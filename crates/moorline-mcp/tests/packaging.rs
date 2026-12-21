//! `packaging/`: the MCPB manifest lists exactly the app's tools at this crate's version, keeps
//! the shape `packaging/mcpb/build.sh` edits, and the skill has valid frontmatter.

use moorline_api::agent::tool_catalog;
use serde_json::Value;
use std::path::PathBuf;

fn packaging(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn manifest() -> Value {
    serde_json::from_str(&packaging("mcpb/manifest.json")).unwrap()
}

#[test]
fn the_manifest_lists_the_catalog_at_this_version() {
    let manifest = manifest();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let tools = manifest["tools"].as_array().unwrap();
    let catalog = tool_catalog();
    assert_eq!(tools.len(), catalog.len());
    for (listed, info) in tools.iter().zip(&catalog) {
        assert_eq!(listed["name"], info.name.as_str());
        assert_eq!(listed["description"], info.description.as_str());
    }
}

#[test]
fn the_manifest_starts_the_bundled_bridge() {
    let manifest = manifest();
    assert_eq!(manifest["manifest_version"], "0.3");
    assert_eq!(manifest["name"], "moorline");
    assert!(manifest["author"]["name"].is_string());
    let server = &manifest["server"];
    assert_eq!(server["type"], "binary");
    assert_eq!(server["entry_point"], "server/moorline-mcp");
    let config = &server["mcp_config"];
    assert_eq!(config["command"], "${__dirname}/server/moorline-mcp");
    assert_eq!(
        config["platform_overrides"]["win32"]["command"],
        "${__dirname}/server/moorline-mcp.exe"
    );
    assert_eq!(config["args"], serde_json::json!([]));
}

#[test]
fn the_platform_list_keeps_the_lines_build_sh_edits() {
    let text = packaging("mcpb/manifest.json");
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let start = lines
        .iter()
        .position(|l| *l == r#""platforms": ["#)
        .unwrap();
    assert_eq!(
        lines[start + 1..start + 4],
        [r#""darwin","#, r#""win32""#, "]"]
    );
    assert!(text.contains(r#""entry_point": "server/moorline-mcp""#));
}

#[test]
fn the_skill_has_a_name_and_a_description() {
    // A Windows checkout with core.autocrlf=true has CRLF here.
    let skill = packaging("skill/SKILL.md").replace("\r\n", "\n");
    let frontmatter = skill
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(head, _)| head)
        .expect("SKILL.md starts with YAML frontmatter");
    let field = |key: &str| {
        frontmatter
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(": "))
            .unwrap_or_else(|| panic!("no `{key}`"))
    };
    let name = field("name");
    assert_eq!(name, "moorline");
    assert!(name.len() <= 64 && name.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
    let description = field("description");
    assert!(
        (50..=1024).contains(&description.len()),
        "{}",
        description.len()
    );
    assert!(skill.lines().count() < 200, "a skill stays short");
}
