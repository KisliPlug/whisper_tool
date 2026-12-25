//! Safe wrappers around the operating system calls that several crates need.

mod clock;
pub mod command;
pub mod error_output;
mod error_text;
mod processor;
mod waiting;
#[cfg(windows)]
pub mod windows;
pub mod worker;

pub use clock::SystemClock;
pub use error_text::{error_text, screen_error};
pub use processor::physical_cores;
pub use waiting::join_while_answering;
