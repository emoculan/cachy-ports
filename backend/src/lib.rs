//! Native Rust backend, D-Bus/KRunner daemon, helper and CLI for CachyOS Port Doctor and Ports.

pub mod apps;
pub mod cli;
pub mod config;
pub mod dbus_service;
pub mod doctor;
pub mod helper;
pub mod netlink;
pub mod ports;
pub mod procfs;
pub mod rules;
pub mod unix_http;
pub mod util;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
