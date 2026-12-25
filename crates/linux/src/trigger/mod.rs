//! Key events from outside. Under Wayland a program cannot see keys that are meant for others, so the
//! compositor starts `whisper-tool --trigger <name> <action>`, which talks to the running program.

mod client;
#[cfg(unix)]
mod connection;
#[cfg(unix)]
mod instance;
mod protocol;
#[cfg(unix)]
mod server;
mod socket_path;

pub use client::{TriggerError, run_client, run_client_with};
#[cfg(unix)]
pub use instance::{InstanceLock, ServerError};
pub use protocol::{Reply, TriggerDispatcher, TriggerNameError, exchange, normalize_label, read_line};
#[cfg(unix)]
pub use server::TriggerServer;
pub use socket_path::{SocketEnvironment, socket_path};
