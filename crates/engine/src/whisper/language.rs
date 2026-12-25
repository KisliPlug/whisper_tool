//! Tells the language of the speech while whisper.cpp works on it.
//!
//! The model needs most of the time to hear, and whisper.cpp always lets it hear the speech before it writes. Asked for
//! the language before that, the model would have to hear the beginning twice. So the question waits for a moment at
//! which whisper.cpp wants to know whether to stop. The first one comes when the model has heard the beginning.

use std::ffi::{c_int, c_void};
use std::{ptr, slice};

use whisper_rs::whisper_rs_sys::{self as sys, whisper_context, whisper_state};
use whisper_rs::{FullParams, get_lang_max_id, get_lang_str};

use super::messages;

/// Gets how probable each language is that the model knows, and returns whether the model shall go on.
pub(super) type Decision<'a> = dyn FnMut(Vec<(String, f32)>) -> bool + 'a;

pub(super) struct Question<'a> {
    decision: &'a mut Decision<'a>,
    threads: c_int,
    progress: Progress,
}

#[derive(Clone, Copy)]
pub(super) enum Progress {
    /// Stays like this when the speech is too short to be heard at all.
    Waiting,
    /// The model hears the beginning.
    Hearing(*mut whisper_context, *mut whisper_state),
    GoesOn,
    Stopped,
    /// The model could not be asked.
    Failed,
}

impl<'a> Question<'a> {
    pub(super) fn new(threads: c_int, decision: &'a mut Decision<'a>) -> Self {
        Self { decision, threads, progress: Progress::Waiting }
    }

    /// Lets whisper.cpp ask the question while it works with these parameters.
    ///
    /// # Safety
    /// Until whisper.cpp has done that, the question must stay in its place, and nobody else may use it.
    pub(super) unsafe fn ask_during(&mut self, parameters: &mut FullParams) {
        let question = ptr::from_mut(self).cast::<c_void>();
        // SAFETY: both functions get the question, which the caller leaves to them.
        unsafe {
            parameters.set_start_encoder_callback(Some(begin));
            parameters.set_start_encoder_callback_user_data(question);
            parameters.set_abort_callback(Some(shall_stop));
            parameters.set_abort_callback_user_data(question);
        }
    }

    pub(super) fn progress(&self) -> Progress {
        self.progress
    }

    fn answer(&mut self, languages: Option<Vec<(String, f32)>>) -> Progress {
        match languages.map(&mut *self.decision) {
            Some(true) => Progress::GoesOn,
            Some(false) => Progress::Stopped,
            None => Progress::Failed,
        }
    }
}

/// whisper.cpp calls this each time before the model hears a part of the speech.
unsafe extern "C" fn begin(
    context: *mut whisper_context,
    state: *mut whisper_state,
    question: *mut c_void,
) -> bool {
    // SAFETY: `ask_during` has passed the question.
    let question = unsafe { &mut *question.cast::<Question>() };
    if matches!(question.progress, Progress::Waiting) {
        question.progress = Progress::Hearing(context, state);
    }
    true
}

/// whisper.cpp calls this each time after the model has heard a part of the speech or has gone on writing.
unsafe extern "C" fn shall_stop(question: *mut c_void) -> bool {
    // SAFETY: `ask_during` has passed the question.
    let question = unsafe { &mut *question.cast::<Question>() };
    let Progress::Hearing(context, state) = question.progress else { return false };
    // SAFETY: whisper.cpp has passed both pointers to `begin` and waits for the answer now.
    let languages = unsafe { heard_languages(context, state, question.threads) };
    question.progress = question.answer(languages);
    let stops = !matches!(question.progress, Progress::GoesOn);
    if stops {
        messages::ignore_next_error();
    }
    stops
}

/// How probable each language is in the part that the model has heard last.
///
/// # Safety
/// Both pointers must be valid, and whisper.cpp must not be calculating with them.
unsafe fn heard_languages(
    context: *mut whisper_context,
    state: *mut whisper_state,
    threads: c_int,
) -> Option<Vec<(String, f32)>> {
    let languages: Vec<&str> = (0..=get_lang_max_id()).filter_map(get_lang_str).collect();
    // SAFETY: the pointers are valid. The model gets one token at the first position. Then the state has a number for
    // each token that could follow, and the languages are consecutive tokens.
    let scores = unsafe {
        // The model begins every text with this token, and the language is the next one. whisper.cpp later takes the
        // probability that nobody speaks from the same scores.
        let start = sys::whisper_token_sot(context);
        if sys::whisper_decode_with_state(context, state, &raw const start, 1, 0, threads) != 0 {
            return None;
        }
        let first = usize::try_from(sys::whisper_token_lang(context, 0)).ok()?;
        slice::from_raw_parts(sys::whisper_get_logits_from_state(state).add(first), languages.len())
    };
    Some(languages.into_iter().map(str::to_owned).zip(probabilities(scores)).collect())
}

/// Makes numbers that add up to 1.
fn probabilities(scores: &[f32]) -> Vec<f32> {
    let highest = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let weights: Vec<f32> = scores.iter().map(|score| (score - highest).exp()).collect();
    let sum: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / sum).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probabilities_add_up_to_one() {
        assert_eq!(probabilities(&[7.0; 4]), [0.25; 4]);
        let [first, second] = probabilities(&[100.0, 100.0 + 3_f32.ln()]).try_into().unwrap();
        assert!((first - 0.25).abs() < 1e-5 && (second - 0.75).abs() < 1e-5, "{first} {second}");
    }

    #[test]
    fn only_the_first_moment_after_the_beginning_counts() {
        let mut decision = |_: Vec<(String, f32)>| -> bool { panic!("nobody may ask now") };
        let mut question = Question::new(1, &mut decision);
        let question = ptr::from_mut(&mut question).cast::<c_void>();
        // SAFETY: the question exists, and its functions touch the null pointers only when they ask.
        unsafe {
            assert!(!shall_stop(question));
            assert!(begin(ptr::null_mut(), ptr::null_mut(), question));
            (*question.cast::<Question>()).progress = Progress::GoesOn;
            assert!(begin(ptr::null_mut(), ptr::null_mut(), question));
            assert!(!shall_stop(question));
        }
    }

    #[test]
    fn the_decision_ends_the_work() {
        let mut is_russian = |languages: Vec<(String, f32)>| languages[0].0 == "ru";
        let mut question = Question::new(1, &mut is_russian);
        let heard = |code: &str| Some(vec![(code.to_owned(), 1.0)]);
        assert!(matches!(question.answer(heard("ru")), Progress::GoesOn));
        assert!(matches!(question.answer(heard("en")), Progress::Stopped));
        assert!(matches!(question.answer(None), Progress::Failed));
    }
}
