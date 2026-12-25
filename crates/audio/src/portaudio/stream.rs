//! One open microphone.

use std::ffi::{c_int, c_ulong, c_void};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use std::{mem, panic, ptr, slice};

use super::bindings::{
    self, PA_ABORT, PA_CONTINUE, PA_FLOAT_32, PA_INPUT_OVERFLOW, PA_NO_FLAG, PA_STREAM_IS_NOT_STOPPED,
    PaStreamParameters,
};
use super::library::{Library, check};
use crate::capture::Capture;
use crate::host::InputStream;

/// 21 ms of sound at 48 kHz.
const FRAMES_PER_BLOCK: c_ulong = 1024;

pub(super) struct Stream {
    handle: *mut c_void,
    /// Belongs to PortAudio until the stream is closed.
    capture: *const Capture,
    is_closed: bool,
    /// The library must not end before the stream.
    _library: Rc<Library>,
}

impl Stream {
    pub(super) fn open(
        library: Rc<Library>,
        device: c_int,
        sample_rate: u32,
        capture: Arc<Capture>,
    ) -> Result<Self, String> {
        let input = PaStreamParameters {
            device,
            channel_count: 1,
            sample_format: PA_FLOAT_32,
            suggested_latency: library.suggested_latency(device),
            host_api_specific_stream_info: ptr::null_mut(),
        };
        let capture = Arc::into_raw(capture);
        let mut handle = ptr::null_mut();
        // SAFETY: PortAudio uses the pointers to `handle` and `input` only during the call. It may use
        // `capture` until the stream is closed; `release` frees it afterwards.
        let code = unsafe {
            bindings::Pa_OpenStream(
                &raw mut handle,
                &raw const input,
                ptr::null(),
                sample_rate.into(),
                FRAMES_PER_BLOCK,
                PA_NO_FLAG,
                Some(receive_block),
                capture.cast_mut().cast(),
            )
        };
        if let Err(error) = check("Error opening InputStream", code) {
            // SAFETY: there is no stream, so nobody else has kept the pointer.
            drop(unsafe { Arc::from_raw(capture) });
            return Err(error);
        }
        Ok(Self { handle, capture, is_closed: false, _library: library })
    }

    /// Closes the stream once, however often it is called.
    fn release(&mut self) -> Result<(), String> {
        if mem::replace(&mut self.is_closed, true) {
            return Ok(());
        }
        // SAFETY: the stream is open, and `is_closed` keeps everybody from using the handle again.
        let code = unsafe { bindings::Pa_CloseStream(self.handle) };
        // After an error the driver may still deliver sound, so `capture` has to exist for ever.
        check("Error closing stream", code)?;
        // SAFETY: the pointer comes from `Arc::into_raw`, and a closed stream does not use it any more.
        drop(unsafe { Arc::from_raw(self.capture) });
        Ok(())
    }
}

impl InputStream for Stream {
    fn start(&mut self) -> Result<(), String> {
        // SAFETY: only `close` and `drop` invalidate the handle, and nothing can be called after them.
        match unsafe { bindings::Pa_StartStream(self.handle) } {
            PA_STREAM_IS_NOT_STOPPED => Ok(()),
            code => check("Error starting stream", code),
        }
    }

    fn is_active(&self) -> bool {
        // SAFETY: as in `start`.
        unsafe { bindings::Pa_IsStreamActive(self.handle) == 1 }
    }

    fn stop(&mut self) -> Result<(), String> {
        // SAFETY: as in `start`.
        check("Error stopping stream", unsafe { bindings::Pa_StopStream(self.handle) })
    }

    fn close(mut self: Box<Self>) -> Result<(), String> {
        self.release()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Without `close` before it this is a panic of the audio thread: nobody is left to hear of an error.
        let _ = self.release();
    }
}

/// PortAudio calls this on a thread of its own. A panic must not reach the C code.
extern "C" fn receive_block(
    input: *const c_void,
    _output: *mut c_void,
    frames: c_ulong,
    _time_info: *const c_void,
    status: c_ulong,
    user_data: *mut c_void,
) -> c_int {
    let received = panic::catch_unwind(|| {
        // SAFETY: `Stream::open` has passed a `Capture` that is not freed before the stream is closed.
        let capture = unsafe { &*user_data.cast::<Capture>() };
        let block: &[f32] = if input.is_null() {
            &[]
        } else {
            // SAFETY: the stream has one channel of `f32`, so there is one sample for each frame.
            unsafe { slice::from_raw_parts(input.cast::<f32>(), frames as usize) }
        };
        capture.receive(block, status & PA_INPUT_OVERFLOW != 0, Instant::now());
    });
    if received.is_ok() { PA_CONTINUE } else { PA_ABORT }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(capture: &Capture, block: &[f32], status: c_ulong) -> c_int {
        let input = if block.is_empty() { ptr::null() } else { block.as_ptr().cast() };
        let user_data = ptr::from_ref(capture).cast_mut().cast();
        receive_block(input, ptr::null_mut(), block.len() as c_ulong, ptr::null(), status, user_data)
    }

    #[test]
    fn the_callback_hands_sound_and_overflow_on() {
        let capture = Capture::new(Arc::default(), Instant::now());
        capture.begin(16_000);
        assert_eq!(call(&capture, &[0.25, -0.5], 0), PA_CONTINUE);
        assert_eq!(call(&capture, &[], 0), PA_CONTINUE);
        assert_eq!(call(&capture, &[0.75], PA_INPUT_OVERFLOW), PA_CONTINUE);
        let captured = capture.finish();
        assert_eq!(captured.samples, [0.25, -0.5, 0.75]);
        assert!(captured.has_overflowed);
    }
}
