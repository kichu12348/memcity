//! memcity-server: HTTP server, embedded frontend/assets, Tier 2 disassembler and Tier 3 explainer.
pub mod addr;
pub mod city;
pub mod config;
pub mod disasm;
pub mod embed;
pub mod error;
pub mod explain;
pub mod server;

pub use config::{LlmConfig, LlmKey};
pub use error::{ApiError, ErrorBody, ErrorDetail};
pub use server::{build_router, build_router_with_extra, serve, serve_with_shutdown, AppState};
