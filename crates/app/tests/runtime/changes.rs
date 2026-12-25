//! Where the program differs from the recorded one on purpose, line by line.
//!
//! The tests in the other modules say what happens instead.

/// A recorded case with another outcome.
pub(crate) struct Change {
    pub(crate) case: usize,
    pub(crate) reason: &'static str,
    /// `- ` begins a line that is missing now, `+ ` a new one.
    pub(crate) lines: &'static [&'static str],
}

pub(crate) const DICTATIONS: &[Change] = &[
    Change {
        case: 1,
        reason: "a text that the user has to paste is no success",
        lines: &[
            "- popup Voice Input Ready | Text copied to clipboard; automatic paste failed. | Action: paste + clipboard | Heard: Привет, мир!",
            "+ popup failed Voice Input Not Pasted | Text copied to clipboard; automatic paste failed. | Action: paste + clipboard | Heard: Привет, мир!",
        ],
    },
    Change {
        case: 13,
        reason: "a text that has arrived nowhere is shown to the user",
        lines: &[
            "- print red Transcription error: clipboard is busy",
            "- log error VOICE_ERROR  | finalize crashed: clipboard is busy",
            "+ print red ✗ \"Привет, мир!\" — neither pasted nor copied: clipboard is busy",
            "+ log error VOICE_ERROR  | neither pasted nor copied: clipboard is busy text='Привет, мир!'",
            "- popup failed Voice Input Failed | Voice processing failed: clipboard is busy | Action: voice-input",
            "+ popup failed Voice Input Failed | The text was neither pasted nor copied: clipboard is busy | Action: paste + clipboard | Heard: Привет, мир!",
        ],
    },
    Change {
        case: 18,
        reason: "one problem is reported once",
        lines: &[
            "- audio stop",
            "- print yellow No audio captured.",
            "- log info VOICE_EMPTY  | no audio captured",
            "- popup failed Voice Input Failed | No audio was captured for voice input. | Action: voice-input",
        ],
    },
    Change { case: 19, reason: "a recording is ended once, after it has begun", lines: &["- audio stop"] },
    Change {
        case: 20,
        reason: "a recording is ended once, after it has begun",
        lines: &["- audio stop", "- log error AUDIO_ERROR  | stale voice recording stop failed: stream lost"],
    },
    Change {
        case: 30,
        reason: "no recording begins before the text of the last one has arrived",
        lines: &[
            "- log info KEY          | voice hotkey pressed",
            "- output capture target",
            "- audio start",
            "- indicator voice Mic (HP 320 FHD Webcam) · MME",
            "- cue VoiceStart",
            "- print red ● Recording...",
            "- indicator off",
            "- cue VoiceStop",
            "- audio stop",
            "- print yellow No audio captured.",
            "- log info VOICE_EMPTY  | no audio captured",
            "- popup failed Voice Input Failed | No audio was captured for voice input. | Action: voice-input",
        ],
    },
    Change {
        case: 32,
        reason: "no recording begins before the text of the last one has arrived",
        lines: &[
            "- log info KEY          | voice hotkey pressed",
            "- output capture target",
            "- audio start",
            "- indicator voice Mic (HP 320 FHD Webcam) · MME",
            "- cue VoiceStart",
            "- print red ● Recording...",
            "- indicator voice Mic (HP 320 FHD Webcam) · MME",
            "- cue VoiceStart",
            "- print red ● Recording...",
            "- indicator off",
            "- cue VoiceStop",
            "- audio stop",
            "- log info VOICE_AUDIO  | duration=1.50s samples=24000 rms=0.050000 peak=0.050000 input=Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 output_sr=16000",
            "- print yellow ◆ Transcribing (1.5s)...",
            "- engine transcribe 24000 samples, configured",
            "- log info VOICE_ASR    | speech=1.23s lang=ru p=0.99 vad=12ms detect=46ms decode=211ms",
            "- output insert \"Привет, мир!\" into window 7",
            "- print green ✓ \"Привет, мир!\" (0.3s) — pasted & copied",
            "- log info VOICE_OK     | duration=1.50s elapsed=0.31s total=0.38s rms=0.050000 peak=0.050000 pasted=True text='Привет, мир!'",
            "- popup Voice Input Ready | Text sent to the active window and copied to clipboard. | Action: paste + clipboard | Heard: Привет, мир!",
        ],
    },
];

pub(crate) const COMMANDS: &[Change] =
    &[Change { case: 13, reason: "a recording is ended once, after it has begun", lines: &["- audio stop"] }];

pub(crate) const TICKS: &[Change] = &[
    Change {
        case: 4,
        reason: "the program always looks for a stop file",
        lines: &[
            "- stop file is there",
            "+ log info SHUTDOWN     | sentinel requested stop",
            "+ print yellow Shutting down...",
            "+ log info EXIT         | reason=clean",
            "+ print cyan Bye! (clean)",
            "+ stop file is gone",
        ],
    },
    Change {
        case: 11,
        reason: "the popup calls the microphone by the same name as all others",
        lines: &[
            "- popup failed Microphone Warmup Timed Out | Startup continued, but the selected microphone may be slow or unavailable. | Input: HP 320",
            "+ popup failed Microphone Warmup Timed Out | Startup continued, but the selected microphone may be slow or unavailable. | Input: Mic (HP 320 FHD Webcam) · MME",
        ],
    },
    Change {
        case: 15,
        reason: "the recording left out that the program ends",
        lines: &[
            "+ print yellow Shutting down...",
            "+ log info EXIT         | reason=clean",
            "+ print cyan Bye! (clean)",
        ],
    },
    Change {
        case: 16,
        reason: "the recording left out that the program ends",
        lines: &[
            "+ print yellow Shutting down...",
            "+ indicator off",
            "+ log info EXIT         | reason=clean",
            "+ print cyan Bye! (clean)",
        ],
    },
    Change {
        case: 17,
        reason: "a stop file that cannot be deleted is one request",
        lines: &[
            "+ print yellow Shutting down...",
            "+ log info EXIT         | reason=clean",
            "+ print cyan Bye! (clean)",
            "- log info SHUTDOWN     | sentinel requested stop",
            "- stop file is gone",
            "+ stop file is there",
        ],
    },
];

pub(crate) const RUNS: &[Change] = &[
    Change {
        case: 9,
        reason: "the model counts as loaded when it has recognized something",
        lines: &["- print yellow Model loaded successfully."],
    },
    Change {
        case: 16,
        reason: "Ctrl+C has the same reason at any time",
        lines: &[
            "- log info EXIT         | reason=clean",
            "- print cyan Bye! (clean)",
            "+ log info EXIT         | reason=keyboard_interrupt",
            "+ print cyan Bye! (keyboard_interrupt)",
        ],
    },
    Change {
        case: 17,
        reason: "nobody knows why the keys have stopped working",
        lines: &[
            "- log error FATAL        | hotkey manager wait() crashed: loop broke",
            "+ log error FATAL        | hotkey manager wait() crashed",
            "- log info EXIT         | reason=exception: loop broke",
            "- print cyan Bye! (exception: loop broke)",
            "+ log info EXIT         | reason=exception: The hotkeys do not work any more. Restart Whisper.",
            "+ print cyan Bye! (exception: The hotkeys do not work any more. Restart Whisper.)",
        ],
    },
    Change {
        case: 20,
        reason: "the steps of the end cannot fail with an error, only with a panic",
        lines: &[
            "- log error SHUTDOWN     | sentinel check failed: hotkeys_stop broke",
            "- log error EXIT_ERROR   | hotkey_mgr.stop failed: hotkeys_stop broke",
            "- log error EXIT_ERROR   | inserter.shutdown failed: inserter_shutdown broke",
            "- log error EXIT_ERROR   | audio_recorder.close failed: recorder_close broke",
            "- log error EXIT_ERROR   | screen.stop failed: screen_stop broke",
            "- log error EXIT_ERROR   | endpoint_monitor.stop failed: monitor_stop broke",
            "- log error EXIT_ERROR   | notifier.stop failed: notifier_stop broke",
            "+ log error EXIT_ERROR   | hotkey_mgr.stop failed: internal error, see activity.log",
            "+ log error EXIT_ERROR   | inserter.shutdown failed: internal error, see activity.log",
            "+ log error EXIT_ERROR   | audio_recorder.close failed: internal error, see activity.log",
            "+ log error EXIT_ERROR   | screen.stop failed: internal error, see activity.log",
            "+ log error EXIT_ERROR   | endpoint_monitor.stop failed: internal error, see activity.log",
        ],
    },
    Change {
        case: 21,
        reason: "a stop file that cannot be deleted is one request",
        lines: &["- log info SHUTDOWN     | sentinel requested stop"],
    },
];
