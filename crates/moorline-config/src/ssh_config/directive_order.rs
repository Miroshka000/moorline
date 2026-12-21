//! The order of `ProxyJump` and `ProxyCommand` inside one block of the config text, for a block
//! that sets both: `ssh` follows the line it reads first, and the parsed config keeps no line
//! order.

use super::keyword::is_keyword;
use ssh2_config::{Host, ParseRule, SshConfig};

/// `ProxyJump` or `ProxyCommand`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Directive {
    Jump,
    Command,
}

/// One block of the text: its `Host` or `Match` line (`None` before the first one), and its
/// first `ProxyJump` and `ProxyCommand` lines with their line numbers.
#[derive(Default)]
struct Block<'t> {
    header: Option<&'t str>,
    jump: Option<(usize, &'t str)>,
    command: Option<(usize, &'t str)>,
}

/// The blocks of `text`, split where the parser starts a new rule: at `Host` and `Match` lines,
/// and at `Include` lines, after which the block goes on as a rule of its own.
fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut blocks = vec![Block::default()];
    for (index, line) in text.lines().enumerate() {
        if is_keyword(line, "host") || is_keyword(line, "match") {
            let header = Some(line);
            blocks.push(Block {
                header,
                ..Block::default()
            });
            continue;
        }
        let Some(block) = blocks.last_mut() else {
            continue;
        };
        if is_keyword(line, "include") {
            let header = block.header;
            blocks.push(Block {
                header,
                ..Block::default()
            });
        } else if is_keyword(line, "proxyjump") {
            block.jump.get_or_insert((index, line));
        } else if is_keyword(line, "proxycommand") {
            block.command.get_or_insert((index, line));
        }
    }
    blocks
}

/// The directive written first in the block of `text` that `rule` was parsed from; `None` when
/// no block of `text` is that rule (it comes from an included file) or several blocks could be.
pub(super) fn written_first(text: &str, rule: &Host) -> Option<Directive> {
    let mut answer = None;
    for block in blocks(text) {
        let (Some((jump_at, _)), Some((command_at, _))) = (block.jump, block.command) else {
            continue;
        };
        if !is_block_of(&block, rule) {
            continue;
        }
        let first = if jump_at < command_at {
            Directive::Jump
        } else {
            Directive::Command
        };
        if answer.is_some_and(|known| known != first) {
            return None;
        }
        answer = Some(first);
    }
    answer
}

/// Whether `block` reads, through the parser that made `rule`, as the same selector with the
/// same two values.
fn is_block_of(block: &Block<'_>, rule: &Host) -> bool {
    let (Some((_, jump)), Some((_, command))) = (block.jump, block.command) else {
        return false;
    };
    let header = block.header.unwrap_or_default().trim();
    let text = format!("{header}\n{}\n{}\n", jump.trim(), command.trim());
    let parsed = SshConfig::default().parse(&mut text.as_bytes(), ParseRule::ALLOW_UNKNOWN_FIELDS);
    let Ok(parsed) = parsed else {
        return false;
    };
    parsed.get_hosts().last().is_some_and(|read| {
        read.pattern == rule.pattern
            && read.criteria == rule.criteria
            && read.params.proxy_jump == rule.params.proxy_jump
            && read.params.proxy_command == rule.params.proxy_command
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule of `config` whose first pattern is `name`.
    fn rule(config: &SshConfig, name: &str) -> Host {
        let hosts = config.get_hosts();
        let found = hosts
            .iter()
            .find(|h| h.pattern.first().is_some_and(|p| p.pattern == name));
        found.unwrap().clone()
    }

    fn parse(text: &str) -> SshConfig {
        SshConfig::default()
            .parse(&mut text.as_bytes(), ParseRule::STRICT)
            .unwrap()
    }

    #[test]
    fn the_first_line_of_the_rule_block_wins() {
        let text = "Host a\n  ProxyJump gw\n  ProxyCommand nc %h %p\n\
                    Host b\n  proxycommand=nc %h %p\n  ProxyJump=gw\n";
        let config = parse(text);
        let first = |name| written_first(text, &rule(&config, name));
        assert_eq!(first("a"), Some(Directive::Jump));
        assert_eq!(first("b"), Some(Directive::Command));
        let other = parse("Host a\n  ProxyJump x\n  ProxyCommand nc %h %p\n");
        assert_eq!(written_first(text, &rule(&other, "a")), None);
    }

    #[test]
    fn includes_split_blocks_and_twin_blocks_are_unknown() {
        let split = "Host a\n  ProxyJump gw\n  Include more.conf\n  ProxyCommand nc %h %p\n";
        let both = parse("Host a\n  ProxyJump gw\n  ProxyCommand nc %h %p\n");
        assert_eq!(written_first(split, &rule(&both, "a")), None);
        let twins = "Host a\n  ProxyJump gw\n  ProxyCommand nc\nHost a\n  ProxyCommand nc\n  \
                     ProxyJump gw\n";
        let config = parse(twins);
        assert_eq!(written_first(twins, &rule(&config, "a")), None);
    }
}
