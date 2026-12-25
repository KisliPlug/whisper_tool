//! The screenshot on its way to this program.

use std::io;
use std::thread::{self, JoinHandle};

use tool_core::screen::RgbImage;
use tool_os::join_while_answering;

/// A screenshot that may still have to come. The window uses that time to get ready.
pub struct Arrival {
    receiving: JoinHandle<io::Result<RgbImage>>,
}

impl Arrival {
    /// `receive` waits for the screenshot, in a thread of its own.
    pub fn start(receive: impl FnOnce() -> io::Result<RgbImage> + Send + 'static) -> io::Result<Self> {
        let receiving = thread::Builder::new().name("screenshot".to_owned()).spawn(receive)?;
        Ok(Self { receiving })
    }

    pub fn is_complete(&self) -> bool {
        self.receiving.is_finished()
    }

    /// Meanwhile the window goes on answering the system.
    pub fn wait(self) -> io::Result<RgbImage> {
        let received = join_while_answering(self.receiving);
        received.unwrap_or_else(|_| Err(io::Error::other("internal error while the screenshot was received")))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn screenshot() -> RgbImage {
        RgbImage { width: 1, height: 1, pixels: vec![1, 2, 3] }
    }

    #[test]
    fn nobody_waits_before_it_is_necessary() {
        let (application, input) = mpsc::channel();
        let arrival = Arrival::start(move || input.recv().map_err(io::Error::other)).unwrap();
        assert!(!arrival.is_complete());
        application.send(screenshot()).unwrap();
        while !arrival.is_complete() {
            thread::yield_now();
        }
        assert_eq!(arrival.wait().unwrap(), screenshot());
    }

    #[test]
    fn the_reason_is_told_when_no_screenshot_comes() {
        let arrival = Arrival::start(|| Err(io::Error::other("nothing has come"))).unwrap();
        assert_eq!(arrival.wait().unwrap_err().to_string(), "nothing has come");
        let arrival = Arrival::start(|| panic!("this panic belongs to the test")).unwrap();
        assert!(arrival.wait().is_err());
    }
}
