//! AI agents driving the app over MCP (`ui/electron-mcp.cjs`, `ui/src/agent/*`).
//!
//! `server.rs` answers the connection on its own threads and knows nothing of figures. Each tool call is handed to
//! the window (`bridge.rs`), which carries it out between two frames on the document the person sees.

pub mod args;
#[cfg(test)]
mod attacks;
pub mod bridge;
pub mod cards;
pub mod doing;
pub mod facts;
pub mod folder;
#[cfg(test)]
mod golden;
pub mod http;
pub mod marks;
pub mod picture;
pub mod reply;
pub mod rounds;
pub mod server;
pub mod state;
pub mod steps;

pub use bridge::{Agents, Waiting};
