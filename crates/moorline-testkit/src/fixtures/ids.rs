//! Fixed ids of the demo fixtures, so tests and screenshots can name them.

use moorline_api::ids::{ForwardId, GroupId, HostId, IdentityId, SnippetId};
use uuid::Uuid;

/// A valid v4-shaped UUID whose first eight bytes spell "moorline" (version nibble set).
const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x6d6f_6f72_6c69_4e65_8000_0000_0000_0000 | n)
}

pub const WEB_1: HostId = HostId(id(0x101));
pub const WEB_2: HostId = HostId(id(0x102));
pub const DB_1: HostId = HostId(id(0x103));
pub const BASTION: HostId = HostId(id(0x104));
pub const STAGING: HostId = HostId(id(0x105));
/// The host whose agent mode is `Hidden`.
pub const BACKUP: HostId = HostId(id(0x106));

pub const PRODUCTION: GroupId = GroupId(id(0x201));
pub const INFRA: GroupId = GroupId(id(0x202));
pub const STAGING_GROUP: GroupId = GroupId(id(0x203));

pub const DEPLOY_KEY: IdentityId = IdentityId(id(0x301));
pub const ADMIN_PASSWORD: IdentityId = IdentityId(id(0x302));
pub const AGENT_KEY: IdentityId = IdentityId(id(0x303));

pub const DISK_USAGE: SnippetId = SnippetId(id(0x401));
pub const RESTART_NGINX: SnippetId = SnippetId(id(0x402));
pub const TAIL_APP_LOG: SnippetId = SnippetId(id(0x403));

pub const POSTGRES_TUNNEL: ForwardId = ForwardId(id(0x501));
pub const STAGING_SOCKS: ForwardId = ForwardId(id(0x502));
