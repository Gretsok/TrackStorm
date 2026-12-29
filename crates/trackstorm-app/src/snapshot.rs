//! Un projet et son journal, prêts à afficher. Fabriqué par le fil des projets, partagé avec
//! l'interface : elle le lit sans jamais attendre la base.

use std::{collections::HashMap, sync::Arc};
use trackstorm_core::{Author, Event, EventBody, Image, Project, TaskId};

/// Un projet du menu, pour toute la vie de la fenêtre.
pub type Slot = u64;

/// Une capture et l'événement où elle est née.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub image: Image,
    /// Place de l'événement dans le journal.
    pub event: usize,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub project: Project,
    /// Du plus ancien au plus récent.
    pub events: Vec<Arc<Event>>,
    by_task: HashMap<TaskId, Vec<usize>>,
    images: HashMap<TaskId, Vec<Shot>>,
    /// Places des versions du plan, de la plus ancienne à la plus récente.
    plans: Vec<usize>,
}

impl Snapshot {
    pub fn new(project: Project, events: impl IntoIterator<Item = Event>) -> Self {
        let mut snapshot = Self {
            project,
            events: Vec::new(),
            by_task: HashMap::new(),
            images: HashMap::new(),
            plans: Vec::new(),
        };
        snapshot.extend(events);
        snapshot
    }

    pub fn extend(&mut self, events: impl IntoIterator<Item = Event>) {
        for event in events {
            let at = self.events.len();
            if matches!(event.body, EventBody::PlanWritten { .. }) {
                self.plans.push(at);
            }
            if let Some(task) = event.task {
                self.by_task.entry(task).or_default().push(at);
                match &event.body {
                    EventBody::Progress { images, .. } => {
                        let shots = images.iter().filter(|i| !i.removed);
                        self.images
                            .entry(task)
                            .or_default()
                            .extend(shots.map(|image| Shot {
                                image: image.clone(),
                                event: at,
                            }));
                    }
                    EventBody::ImageRemoved { number, .. } => {
                        if let Some(shots) = self.images.get_mut(&task) {
                            shots.retain(|s| s.image.number != *number);
                        }
                    }
                    _ => {}
                }
            }
            self.events.push(Arc::new(event));
        }
    }

    /// Le journal d'une tâche, du plus récent au plus ancien.
    pub fn log(&self, task: TaskId) -> impl Iterator<Item = &Arc<Event>> {
        let places = self.by_task.get(&task).into_iter().flatten();
        places.rev().map(|at| &self.events[*at])
    }

    /// Les preuves données avec cette demande de validation, dans l'ordre.
    pub fn proofs_of(&self, submission: &Event) -> Vec<&Arc<Event>> {
        let end = self.events.partition_point(|e| e.seq < submission.seq);
        let with = |e: &&Arc<Event>| same_gesture(e, submission) && is_proof(e);
        let mut proofs: Vec<_> = self.events[..end].iter().rev().take_while(with).collect();
        proofs.reverse();
        proofs
    }

    /// Cette preuve se lit déjà dans la demande de validation qui l'accompagne.
    pub fn is_told_later(&self, event: &Event) -> bool {
        if !is_proof(event) {
            return false;
        }
        let start = self.events.partition_point(|e| e.seq <= event.seq);
        let after = self.events[start..].iter();
        let mut after = after.filter(|e| !(same_gesture(e, event) && is_proof(e)));
        let next = after.next();
        next.is_some_and(|e| {
            same_gesture(e, event) && matches!(e.body, EventBody::Submitted { .. })
        })
    }

    pub fn latest(&self, task: TaskId) -> Option<&Event> {
        self.log(task).next().map(Arc::as_ref)
    }

    /// Les captures d'une tâche, de la plus ancienne à la plus récente.
    pub fn images(&self, task: TaskId) -> &[Shot] {
        self.images.get(&task).map_or(&[], Vec::as_slice)
    }

    /// Ce que le plan a dit, du plus récent au plus ancien.
    pub fn plans(&self) -> impl Iterator<Item = &Arc<Event>> {
        self.plans.iter().rev().map(|at| &self.events[*at])
    }

    /// Le nom qu'on lit dans une cellule : celui de la personne, ou le libellé de la session.
    pub fn short_name(&self, who: &Author) -> String {
        match who {
            Author::Human(name) => name.clone(),
            Author::Agent(id) => match self.project.session(*id) {
                Some(s) if !s.label.is_empty() => s.label.clone(),
                Some(s) => format!("S{}", s.number),
                None => "?".into(),
            },
            Author::System => "TrackStorm".into(),
        }
    }
}
fn is_proof(event: &Event) -> bool {
    matches!(event.body, EventBody::Verified { .. })
}

/// Écrits d'un même geste : même auteur, même tâche, même instant.
fn same_gesture(a: &Event, b: &Event) -> bool {
    (a.at, a.task, &a.by) == (b.at, b.task, &b.by)
}
