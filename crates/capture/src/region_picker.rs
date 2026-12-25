//! Marks a region while the screen goes on changing.

use tool_core::screen::{Rect, RegionPicker, ScreenError};

use crate::cancellation::Cancellation;
use crate::canvas::Background;
use crate::desktop::desktop_area;
use crate::picker_window::pick_region;

#[derive(Default)]
pub(crate) struct LiveScreen {
    cancellation: Cancellation,
}

impl RegionPicker for LiveScreen {
    fn pick(&self) -> Result<Option<Rect>, ScreenError> {
        let selection = self.cancellation.begin()?;
        pick_region(desktop_area()?, Background::Plain, &selection)
    }

    fn cancel(&self) {
        self.cancellation.cancel();
    }
}
