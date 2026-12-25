//! Windows only.

mod answer;
mod answering;
mod error_dialogs;
mod memory_bitmap;
mod monitor;
mod mouse;
mod process_group;
mod wide;
mod window;

pub use answer::check;
pub(crate) use answering::answer_until_end_of;
pub use error_dialogs::suppress_error_dialogs;
pub use memory_bitmap::MemoryBitmap;
pub use monitor::free_part_of_monitor;
pub use mouse::lines_per_notch;
pub use process_group::ProcessGroup;
pub use wide::{text_until_zero, wide};
pub use window::{Window, WindowHandler, WindowSpec, run_message_loop};
