//! Sons de l'interface : de courtes notes synthétisées, aucun fichier audio.
//!
//! [`score`] dit ce qu'on entend, [`synth`] le calcule, [`speaker`] le joue dans un fil à part.
//! L'application ne parle qu'à [`SoundOutput`] : une machine sans sortie audio, ou un test, se
//! contente de [`SilentOutput`].

mod mixer;
mod score;
mod speaker;
mod synth;

pub use score::Cue;
pub use speaker::Speaker;

/// Un son à jouer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub cue: Cue,
    /// De -1 (à gauche) à 1 (à droite) : le son vient de l'endroit du geste.
    pub pan: f32,
    /// 1 : niveau normal de ce son.
    pub gain: f32,
    /// Degré d'une gamme pentatonique : des gestes enchaînés montent et descendent sans jamais
    /// sonner faux.
    pub degree: u8,
    /// Points vérifiés d'un coup : autant de notes qui montent avant l'accord final.
    pub steps: u8,
}

impl Sound {
    pub const fn new(cue: Cue) -> Self {
        Self {
            cue,
            pan: 0.0,
            gain: 1.0,
            degree: 0,
            steps: 0,
        }
    }

    pub const fn with_pan(mut self, pan: f32) -> Self {
        self.pan = pan;
        self
    }

    /// Au-delà de six, on n'entend plus une montée mais une rafale.
    pub fn with_steps(mut self, steps: usize) -> Self {
        self.steps = u8::try_from(steps.min(6)).unwrap_or(6);
        self
    }
}

/// Ce qui fait entendre les sons. Aucun appel n'attend ni n'échoue.
pub trait SoundOutput {
    fn play(&self, sound: Sound);
    /// De 0 (muet) à 100.
    fn set_volume(&self, volume: u8);
}

/// Aucun son : tests, captures.
pub struct SilentOutput;

impl SoundOutput for SilentOutput {
    fn play(&self, _: Sound) {}
    fn set_volume(&self, _: u8) {}
}
