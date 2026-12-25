//! The editor for screenshots: notes, shapes and texts on a picture.
//!
//! The application starts it as a program of its own for every picture, already before there is one, see
//! [`arrival`], and gets an [`outcome`] back. [`workspace::Workspace`] holds all that the window shows and knows
//! nothing about windows. [`render`] draws the items, for the window and for the saved pictures. [`window`] puts
//! both together.

pub mod arrival;
pub mod color;
pub mod document;
pub mod draft;
pub mod editor;
pub mod export;
pub mod geometry;
pub mod history;
pub mod item;
pub mod metadata;
pub mod outcome;
pub mod render;
pub mod shortcuts;
pub mod tool;
pub mod wheel;
pub mod window;
pub mod workspace;
pub mod zoom;
