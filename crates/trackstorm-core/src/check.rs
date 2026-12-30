//! Les règles qu'un état doit toujours respecter. Contrôlées après chaque lecture d'un fichier, qui
//! peut être abîmé ou hostile, et par les tests aléatoires après chaque commande.

use crate::{model::*, repository::*};
use std::collections::{BTreeMap, BTreeSet};

impl Project {
    /// La première règle brisée, en clair, pour un message d'erreur technique.
    pub fn check(&self) -> Result<(), String> {
        // Ces deux-là finissent dans une adresse qu'on ouvre ou une commande qu'on lance.
        if let Some(repository) = &self.repository
            && normalize_repository(repository).as_ref() != Some(repository)
        {
            return Err("invalid repository".into());
        }
        if self.plan.as_ref().is_some_and(|p| p.seq > self.last_seq) {
            return Err("plan from the future".into());
        }
        let mut numbers = BTreeSet::new();
        let mut questions = BTreeSet::new();
        for task in self.all_tasks() {
            let name = self.task_ref(task.id);
            let fail = |what: &str| Err(format!("{name}: {what}"));
            if !(1..self.next_task).contains(&task.number) || !numbers.insert(task.number) {
                return fail("invalid or duplicate number");
            }
            if !task.branch.is_empty() && !valid_branch(&task.branch) {
                return fail("invalid branch");
            }
            for id in task
                .requires
                .iter()
                .chain(&task.related)
                .chain(&task.parent)
            {
                if self.task(*id).is_none() {
                    return fail("link to an unknown task");
                }
            }
            for related in &task.related {
                if self
                    .task(*related)
                    .is_some_and(|t| !t.related.contains(&task.id))
                {
                    return fail("one-way related link");
                }
            }
            let mut criteria = BTreeSet::new();
            for criterion in &task.criteria {
                let number = criterion.number;
                if !(1..task.next_criterion).contains(&number) || !criteria.insert(number) {
                    return fail("invalid or duplicate criterion number");
                }
            }
            for question in &task.questions {
                let number = question.number;
                if !(1..self.next_question).contains(&number) || !questions.insert(number) {
                    return fail("invalid or duplicate question number");
                }
            }
            for participation in &task.participations {
                if let Author::Agent(id) = &participation.who
                    && self.session(*id).is_none()
                {
                    return fail("participation of an unknown session");
                }
            }
            let owners = task
                .active_participations()
                .filter(|p| p.role == Role::Owner);
            if owners.count() > 1 {
                return fail("several owners");
            }
            let mut present = BTreeSet::new();
            if !task.active_participations().all(|p| present.insert(&p.who)) {
                return fail("the same participant twice");
            }
            if !task.status.is_open() && !present.is_empty() {
                return fail("participants on a closed task");
            }
            if task.status.is_open() == task.closed_at.is_some() {
                return fail("closing date does not match the status");
            }
            if let Some(parent) = task.parent.and_then(|id| self.task(id))
                && task.status.is_open()
                && !parent.status.is_open()
            {
                return fail("open task in a closed parent");
            }
        }
        let mut sessions = BTreeSet::new();
        for session in self.sessions.values() {
            let number = session.number;
            if !(1..self.next_session).contains(&number) || !sessions.insert(number) {
                return Err(format!("S{number}: invalid or duplicate number"));
            }
        }
        if self.has_waiting_loop() {
            return Err("tasks wait for each other".into());
        }
        Ok(())
    }

    /// Retire tour à tour les tâches qui n'attendent plus personne : s'il en reste, elles forment
    /// une boucle. En temps linéaire, car un fichier peut en contenir beaucoup.
    fn has_waiting_loop(&self) -> bool {
        let mut waits: BTreeMap<_, usize> = self.tasks.keys().map(|id| (*id, 0)).collect();
        let mut awaited_by: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut link = |waiting, awaited| {
            *waits.entry(waiting).or_default() += 1;
            awaited_by.entry(awaited).or_default().push(waiting);
        };
        for task in self.all_tasks() {
            for id in &task.requires {
                link(task.id, *id);
            }
            if let Some(parent) = task.parent {
                link(parent, task.id);
            }
        }
        let free = waits.iter().filter(|(_, n)| **n == 0);
        let mut free: Vec<_> = free.map(|(id, _)| *id).collect();
        let mut removed = 0;
        while let Some(id) = free.pop() {
            removed += 1;
            for waiting in awaited_by.remove(&id).unwrap_or_default() {
                let left = waits.entry(waiting).or_default();
                *left -= 1;
                if *left == 0 {
                    free.push(waiting);
                }
            }
        }
        removed < self.tasks.len()
    }
}
