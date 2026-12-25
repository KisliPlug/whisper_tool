//! The whole program without a desktop: all services are made up, and the tests decide about time.

#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

mod behaviour;
mod changes;
mod dictation;
mod engine;
mod failures;
mod fakes;
mod microphone;
mod real_threads;
mod recorded;
mod replays;
mod slow_microphone;
mod start_and_stop;
mod time;
mod trace;
mod world;
