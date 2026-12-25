//! Screenshots, region recordings and what is saved of them.

mod editing;
pub mod messages;
pub mod naming;
mod orders;
mod panics;
pub mod pictures;
mod recordings;
mod saving;
mod service;
mod shared;
pub mod shot;
mod status;
pub mod store;
pub mod video;
mod worker;

pub use service::{Components, ScreenOptions, ScreenPorts, ScreenService, VideoPorts};
