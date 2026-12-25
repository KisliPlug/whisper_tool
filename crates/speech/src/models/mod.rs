//! Model files: which one the configuration asks for, where it comes from and whether it is whole.

mod catalog;
mod choice;
mod store;

pub use catalog::is_silence_model;
pub(crate) use catalog::{PublishedFile, silence_model};
pub(crate) use choice::{ComputeType, Model};
#[cfg(test)]
pub(crate) use store::Unreachable;
pub use store::{ModelSource, ModelStore};
