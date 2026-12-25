//! What whisper.cpp runs on: a graphics card with the feature `cuda`, otherwise the processor.

use std::ffi::c_int;
use std::ptr;

use tool_os::{Cores, cores};
use whisper_rs::whisper_rs_sys as sys;

use super::messages;
use crate::service::LoadError;

/// The card does the work. More threads only wait for a processor core, which takes long on a busy computer.
const THREADS_BESIDE_CARD: u16 = 1;

/// With 6 fast and 8 slow cores on a busy computer, 10 threads need a sixth less time than 6. 14 threads are no faster,
/// and they take a third more processor time.
const ENOUGH_THREADS: usize = 10;

pub(super) struct Hardware {
    /// The number whisper.cpp gives the graphics card. `None` is the processor.
    pub(super) card: Option<c_int>,
    pub(super) threads: u16,
}

impl Hardware {
    /// whisper.cpp uses the processor without complaint when it cannot start the card, and it ends the
    /// process when the model does not fit. So the card is tried first.
    pub(super) fn choose(model_size: u64) -> Result<Self, LoadError> {
        if !cfg!(feature = "cuda") {
            return Ok(Self { card: None, threads: threads_on(cores()) });
        }
        let cards = cards();
        let Some((number, card)) = first_dedicated(&cards) else {
            let message = "there is no usable NVIDIA graphics card".to_owned();
            return Err(LoadError::device(messages::with_reason(message)));
        };
        if !card.accepts(model_size) {
            let message = format!("the graphics card has no {} MiB free for the model", model_size >> 20);
            return Err(LoadError::device(message));
        }
        Ok(Self { card: Some(number), threads: THREADS_BESIDE_CARD })
    }
}

/// Slow cores only help out where a processor has few fast ones.
fn threads_on(cores: Cores) -> u16 {
    u16::try_from(cores.fast.max(ENOUGH_THREADS).min(cores.all)).unwrap_or(u16::MAX)
}

struct Card {
    device: sys::ggml_backend_dev_t,
    integrated: bool,
}

/// All cards in the order in which whisper.cpp numbers them.
fn cards() -> Vec<Card> {
    // SAFETY: the function only fills the list of devices when it is called first.
    let count = unsafe { sys::ggml_backend_dev_count() };
    let card = |position| {
        // SAFETY: the position is below the count, and a device in the list stays there.
        let (device, kind) = unsafe {
            let device = sys::ggml_backend_dev_get(position);
            (device, sys::ggml_backend_dev_type(device))
        };
        let integrated = match kind {
            sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_GPU => false,
            sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_IGPU => true,
            _ => return None,
        };
        Some(Card { device, integrated })
    };
    (0..count).filter_map(card).collect()
}

/// An integrated card is no faster than the processor, but it has a number like the others.
fn first_dedicated(cards: &[Card]) -> Option<(c_int, &Card)> {
    (0..).zip(cards).find(|(_, card)| !card.integrated)
}

impl Card {
    /// Whether the card starts and can reserve this many bytes.
    fn accepts(&self, bytes: u64) -> bool {
        let Ok(bytes) = usize::try_from(bytes) else { return false };
        // SAFETY: the device comes from the list. Backend and buffer are freed once, the buffer first;
        // freeing a buffer that is null does nothing.
        unsafe {
            let backend = sys::ggml_backend_dev_init(self.device, ptr::null());
            if backend.is_null() {
                return false;
            }
            let buffer = sys::ggml_backend_alloc_buffer(backend, bytes);
            sys::ggml_backend_buffer_free(buffer);
            sys::ggml_backend_free(backend);
            !buffer.is_null()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(integrated: bool) -> Card {
        Card { device: ptr::null_mut(), integrated }
    }

    #[test]
    fn integrated_cards_are_passed_over_but_counted() {
        let cards = [card(true), card(false), card(false)];
        assert_eq!(first_dedicated(&cards).map(|(number, _)| number), Some(1));
        assert!(first_dedicated(&[card(true)]).is_none());
        assert!(first_dedicated(&[]).is_none());
    }

    #[test]
    fn slow_cores_only_help_out() {
        for (fast, all, threads) in [(4, 4, 4), (12, 12, 12), (2, 10, 10), (6, 14, 10), (8, 24, 10)] {
            assert_eq!(threads_on(Cores { all, fast }), threads, "{fast} of {all}");
        }
    }

    #[test]
    #[cfg(not(feature = "cuda"))]
    fn without_cuda_the_processor_works() {
        let hardware = Hardware::choose(1).unwrap();
        assert_eq!((hardware.card, hardware.threads), (None, threads_on(cores())));
    }
}
