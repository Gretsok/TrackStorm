//! La partition : ce que fait entendre chaque moment. Tout est en ré majeur pentatonique, pour que
//! deux sons proches s'accordent. Les plus fréquents sont les plus courts et les plus discrets.

/// Moment à faire entendre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    /// Un bouton, une case, un onglet, un choix.
    Press,
    /// La fiche ou une capture s'ouvre.
    Open,
    Close,
    /// Une tâche créée, une saisie gardée.
    Create,
    /// Une réponse ou un message part vers un agent.
    Send,
    /// J'ai validé une tâche : les points vérifiés montent, puis un accord.
    Approve,
    /// Un agent a terminé.
    Finished,
    /// Un agent raconte son travail.
    News,
    /// Un agent a besoin de moi : question, ou travail à valider.
    Call,
    /// Un agent s'est arrêté au milieu d'une tâche.
    Stopped,
    /// Le geste est refusé.
    Refuse,
}

/// Écart entre deux points vérifiés : le même que celui des traits à l'écran.
pub const STEP: f32 = 0.09;
const RISE: [f32; 6] = [587.33, 659.26, 739.99, 880.0, 987.77, 1174.66];

impl Cue {
    pub const ALL: [Self; 11] = [
        Self::Press,
        Self::Open,
        Self::Close,
        Self::Create,
        Self::Send,
        Self::Approve,
        Self::Finished,
        Self::News,
        Self::Call,
        Self::Stopped,
        Self::Refuse,
    ];

    pub(crate) fn notes(self, steps: u8) -> Vec<Note> {
        // Départ, hauteur, niveau, extinction, hauteur de départ, souffle : les champs de `Note`.
        let rows: &[[f32; 6]] = match self {
            Self::Press => &[[0.0, 880.0, 0.07, 0.014, 1.0, 0.6]],
            Self::Open => &[
                [0.0, 440.0, 0.12, 0.05, 0.9, 0.4],
                [0.045, 587.33, 0.12, 0.07, 1.0, 0.1],
            ],
            Self::Close => &[
                [0.0, 587.33, 0.1, 0.04, 1.0, 0.3],
                [0.045, 440.0, 0.12, 0.06, 1.0, 0.1],
            ],
            Self::Create => &[
                [0.0, 440.0, 0.24, 0.05, 0.6, 0.3],
                [0.06, 587.33, 0.24, 0.09, 1.0, 0.1],
            ],
            Self::Send => &[
                [0.0, 587.33, 0.16, 0.04, 0.8, 0.9],
                [0.07, 987.77, 0.14, 0.08, 1.0, 0.1],
            ],
            Self::Approve => &[
                [0.0, 587.33, 0.2, 0.18, 1.0, 0.1],
                [0.07, 880.0, 0.2, 0.2, 1.0, 0.0],
                [0.14, 1174.66, 0.2, 0.34, 1.0, 0.0],
            ],
            Self::Finished => &[
                [0.0, 880.0, 0.14, 0.12, 1.0, 0.1],
                [0.09, 1174.66, 0.13, 0.2, 1.0, 0.0],
            ],
            Self::News => &[[0.0, 739.99, 0.1, 0.09, 1.0, 0.1]],
            Self::Call => &[
                [0.0, 659.26, 0.26, 0.12, 1.0, 0.1],
                [0.13, 880.0, 0.28, 0.26, 1.0, 0.0],
            ],
            Self::Stopped => &[
                [0.0, 440.0, 0.24, 0.14, 1.0, 0.2],
                [0.16, 329.63, 0.26, 0.26, 1.0, 0.1],
            ],
            Self::Refuse => &[
                [0.0, 164.81, 0.28, 0.05, 1.1, 0.4],
                [0.1, 146.83, 0.28, 0.07, 1.1, 0.4],
            ],
        };
        let steps = if self.climbs() { steps } else { 0 };
        let climb = RISE.iter().cycle().take(usize::from(steps));
        let climb = climb.enumerate().map(|(i, hertz)| Note {
            delay: i as f32 * STEP,
            hertz: *hertz,
            gain: 0.13,
            decay: 0.06,
            from: 1.0,
            breath: 0.2,
        });
        let after = f32::from(steps) * STEP;
        let end = rows.iter().map(|row| Note {
            delay: row[0] + after,
            ..Note::from_row(*row)
        });
        climb.chain(end).collect()
    }

    fn climbs(self) -> bool {
        matches!(self, Self::Approve | Self::Finished)
    }

    /// Écart minimal, en secondes, entre deux fois le même son. Dix agents qui parlent ensemble
    /// ne font qu'une nouvelle.
    pub(crate) fn min_interval(self) -> f32 {
        match self {
            Self::News => 3.0,
            Self::Call | Self::Stopped | Self::Finished => 1.0,
            _ => 0.03,
        }
    }

    /// Enchaîné, ce son se promène dans la gamme. Ceux qui disent quelque chose de précis se
    /// reconnaissent à coup sûr : ils ne changent pas.
    pub(crate) fn wanders(self) -> bool {
        matches!(self, Self::Press | Self::Create)
    }
}

/// Une note : elle s'éteint d'elle-même.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Note {
    /// Départ, en secondes.
    pub delay: f32,
    pub hertz: f32,
    pub gain: f32,
    /// Temps d'extinction, en secondes.
    pub decay: f32,
    /// Hauteur de départ, rapportée à `hertz` : au-dessous de 1 la note monte, au-dessus elle
    /// tombe.
    pub from: f32,
    /// Part de souffle à l'attaque : le contact.
    pub breath: f32,
}

impl Note {
    fn from_row([delay, hertz, gain, decay, from, breath]: [f32; 6]) -> Self {
        Self {
            delay,
            hertz,
            gain,
            decay,
            from,
            breath,
        }
    }
}

pub(crate) struct Voicing {
    /// Rapport à la fondamentale, niveau, durée relative.
    pub partials: &'static [(f32, f32, f32)],
    pub breath: f32,
    /// Coupure du souffle, en hertz.
    pub cutoff: f32,
    pub length: f32,
    /// Ampleur du glissement des notes qui montent, puis de celles qui tombent.
    pub rise: f32,
    pub fall: f32,
    /// Montée du son, en secondes : plus elle est lente, plus le contact est doux.
    pub attack: f32,
}

/// Une lame de bois feutrée : la fondamentale, un peu d'octave, un éclat bref.
pub(crate) const VOICING: Voicing = Voicing {
    partials: &[(1.0, 1.0, 1.0), (2.0, 0.12, 0.5), (3.93, 0.09, 0.28)],
    breath: 0.22,
    cutoff: 900.0,
    length: 1.0,
    rise: 0.4,
    fall: 0.4,
    attack: 0.004,
};

/// Demi-tons d'une gamme pentatonique majeure.
pub(crate) fn semitones(degree: u8) -> f32 {
    const SCALE: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];
    SCALE[usize::from(degree) % SCALE.len()]
}
