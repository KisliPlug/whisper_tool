//! Short beeps that tell the user what happens without looking at the screen.

/// One beep of a cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone {
    pub hertz: u32,
    pub milliseconds: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    VoiceStart,
    VoiceStop,
    VoiceError,
    VideoStart,
    VideoStop,
    Shutter,
}

impl Cue {
    /// The beeps in the order in which they are played.
    pub const fn tones(self) -> &'static [Tone] {
        match self {
            Self::VoiceStart => const { &[tone(800, 150)] },
            Self::VoiceStop => const { &[tone(400, 150)] },
            Self::VoiceError => const { &[tone(300, 100), tone(300, 100)] },
            Self::VideoStart => const { &[tone(660, 80), tone(988, 100)] },
            Self::VideoStop => const { &[tone(988, 70), tone(660, 110)] },
            Self::Shutter => const { &[tone(1500, 40)] },
        }
    }
}

const fn tone(hertz: u32, milliseconds: u32) -> Tone {
    Tone { hertz, milliseconds }
}

/// Plays cues one after another without making the caller wait.
pub trait CuePlayer: Send + Sync {
    fn play(&self, cue: Cue);
}
