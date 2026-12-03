//! The add-on's engine side, with no UI: the MCP bridge the `claude` CLI starts, the loopback
//! channel between that bridge and the panel, the CLI runner, the command policy and the token.
//!
//! `channel`, `random` and the MCP framing in `bridge` are app-agnostic: they are the first
//! candidates to move to `shared/` once a second add-on needs them (see docs/creating-an-addon.md).

pub mod bridge;
pub(crate) mod channel;
pub(crate) mod claude;
pub mod policy;
pub(crate) mod random;
