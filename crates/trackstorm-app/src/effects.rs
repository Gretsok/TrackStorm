//! Ce qui vient d'arriver, tâche par tâche : de quoi éclairer une ligne, tracer une coche, choisir
//! un son. Rien ici n'est nécessaire pour comprendre l'écran.

use crate::{motion, snapshot::Snapshot, worker::Slot};
use egui::Context;
use std::collections::HashMap;
use trackstorm_core::{Author, Event, EventBody, Millis, Phase, TaskId};
use trackstorm_sound::{Cue, Sound};

/// Écart entre deux traits qui se remplissent ; le même que dans le son.
pub const STEP: f32 = 0.09;
const FILL: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    /// Une nouvelle s'écrit dans sa cellule.
    News,
    /// L'état change.
    Phase,
    /// La tâche est terminée.
    Done,
    /// Un point de plus est vérifié ; le nombre d'avant est gardé à part.
    Points,
}

impl Effect {
    pub fn seconds(self) -> f32 {
        match self {
            Self::News => 1.8,
            Self::Phase => 0.46,
            Self::Done => 1.0,
            Self::Points => 1.4,
        }
    }
}

#[derive(Default)]
pub struct Effects {
    started: HashMap<(Slot, TaskId, Effect), f64>,
    points_before: HashMap<(Slot, TaskId), usize>,
}

impl Effects {
    fn start(&mut self, now: f64, slot: Slot, task: TaskId, effect: Effect) {
        self.started.insert((slot, task, effect), now);
    }

    /// Avancement de 0 à 1 ; `None` au repos ou sans animations.
    pub fn progress(&self, ctx: &Context, slot: Slot, task: TaskId, effect: Effect) -> Option<f32> {
        let start = *self.started.get(&(slot, task, effect))?;
        let t = motion::progress(ctx, start, effect.seconds());
        (t < 1.0).then_some(t)
    }

    /// Points remplis à l'écran, pour `done` points vérifiés en vrai.
    pub fn points(&self, ctx: &Context, slot: Slot, task: TaskId, done: usize) -> f32 {
        let Some(t) = self.progress(ctx, slot, task, Effect::Points) else {
            return done as f32;
        };
        let before = self.points_before.get(&(slot, task)).copied().unwrap_or(0);
        if before >= done {
            return done as f32;
        }
        let seconds = t * Effect::Points.seconds();
        (before..done)
            .enumerate()
            .fold(before as f32, |sum, (i, _)| {
                let part = (seconds - i as f32 * STEP) / FILL;
                sum + motion::ease_out(part.clamp(0.0, 1.0))
            })
    }

    pub fn forget_finished(&mut self, now: f64) {
        self.started
            .retain(|(_, _, effect), start| now - *start < f64::from(effect.seconds()) + 0.5);
        let started = &self.started;
        self.points_before
            .retain(|(slot, task), _| started.contains_key(&(*slot, *task, Effect::Points)));
    }

    /// Compare deux états et lance ce qu'il faut. Rend le son le plus utile, s'il y en a un.
    pub fn arrivals(
        &mut self,
        time: f64,
        slot: Slot,
        me: &str,
        old: &Seen,
        new: &Seen,
    ) -> Arrivals {
        let mut out = Arrivals::default();
        for (task, now) in &new.0 {
            let Some(before) = old.0.get(task) else {
                continue;
            };
            if now.phase != before.phase {
                self.start(time, slot, *task, Effect::Phase);
                match now.phase {
                    Phase::Done => {
                        self.start(time, slot, *task, Effect::Done);
                        out.finished = Some(now.points.max(out.finished.unwrap_or(0)));
                    }
                    Phase::Question | Phase::Review => out.call = true,
                    Phase::Stopped => out.stopped = true,
                    _ => {}
                }
            }
            if now.points > before.points {
                self.points_before.insert((slot, *task), before.points);
                self.start(time, slot, *task, Effect::Points);
            }
            if now.last_event != before.last_event {
                self.start(time, slot, *task, Effect::News);
                out.news |= now.told_by_agent;
            }
            // Mes propres gestes ont déjà leur son.
            if now.last_by_me(me) && now.last_event != before.last_event {
                out.finished = None;
            }
        }
        out
    }
}

/// Ce qui est arrivé pendant qu'on regardait, ou pendant qu'on était ailleurs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrivals {
    /// Un agent a besoin de moi.
    pub call: bool,
    pub stopped: bool,
    /// Un agent a terminé ; le nombre de points vérifiés.
    pub finished: Option<usize>,
    pub news: bool,
}

impl Arrivals {
    /// Un seul son par lot : le plus important.
    pub fn sound(self) -> Option<Sound> {
        if self.call {
            Some(Sound::new(Cue::Call))
        } else if self.stopped {
            Some(Sound::new(Cue::Stopped))
        } else if let Some(points) = self.finished {
            Some(Sound::new(Cue::Finished).with_steps(points.min(3)))
        } else {
            self.news.then_some(Sound::new(Cue::News))
        }
    }
}

/// Ce qu'on retient de chaque tâche pour voir ce qui change.
#[derive(Clone, Debug, Default)]
pub struct Seen(HashMap<TaskId, SeenTask>);

#[derive(Clone, Debug)]
struct SeenTask {
    phase: Phase,
    points: usize,
    last_event: i64,
    last_author: Option<Author>,
    told_by_agent: bool,
}

impl SeenTask {
    fn last_by_me(&self, me: &str) -> bool {
        matches!(&self.last_author, Some(Author::Human(name)) if name == me)
    }
}

impl Seen {
    pub fn of(snapshot: &Snapshot, now: Millis) -> Self {
        let project = &snapshot.project;
        let seen = |task: &trackstorm_core::Task| {
            let last: Option<&Event> = snapshot.latest(task.id);
            let agent = |e: &Event| matches!(e.by, Author::Agent(_));
            let quiet = |e: &Event| matches!(e.body, EventBody::Verified { .. });
            SeenTask {
                phase: project.phase(task, now),
                points: task.progress().0,
                last_event: last.map_or(0, |e| e.seq),
                last_author: last.map(|e| e.by.clone()),
                told_by_agent: last.is_some_and(|e| agent(e) && !quiet(e)),
            }
        };
        Self(project.all_tasks().map(|t| (t.id, seen(t))).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(phase: Phase, points: usize, last_event: i64, by: Author) -> (TaskId, SeenTask) {
        let agent = matches!(by, Author::Agent(_));
        let task = SeenTask {
            phase,
            points,
            last_event,
            last_author: Some(by),
            told_by_agent: agent,
        };
        (TaskId::new(), task)
    }

    fn compare(before: (Phase, usize), after: (Phase, usize), by: Author) -> Arrivals {
        let (id, old) = seen(before.0, before.1, 1, Author::System);
        let (_, new) = seen(after.0, after.1, 2, by);
        let old = Seen(HashMap::from([(id, old)]));
        let new = Seen(HashMap::from([(id, new)]));
        Effects::default().arrivals(0.0, 1, "Ana", &old, &new)
    }

    #[test]
    fn what_needs_me_is_heard_before_the_rest() {
        let agent = Author::Agent(trackstorm_core::SessionId::new());
        let working = (Phase::InProgress, 1);
        let cue = |after, by: &Author| compare(working, after, by.clone()).sound().map(|s| s.cue);
        assert_eq!(cue((Phase::Question, 1), &agent), Some(Cue::Call));
        assert_eq!(cue((Phase::Review, 2), &agent), Some(Cue::Call));
        assert_eq!(cue((Phase::Done, 3), &agent), Some(Cue::Finished));
        assert_eq!(cue((Phase::InProgress, 1), &agent), Some(Cue::News));
        let me = Author::Human("Ana".into());
        assert_eq!(cue((Phase::Done, 1), &me), None, "mon geste a déjà son son");
    }

    #[test]
    fn a_task_seen_for_the_first_time_makes_no_noise() {
        let agent = Author::Agent(trackstorm_core::SessionId::new());
        let (id, new) = seen(Phase::Question, 0, 5, agent);
        let new = Seen(HashMap::from([(id, new)]));
        let out = Effects::default().arrivals(0.0, 1, "Ana", &Seen::default(), &new);
        assert_eq!(out, Arrivals::default());
    }
}
