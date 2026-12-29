//! Ce que les refus, les événements et les états disent à une personne ou à une IA. Partagé par
//! toutes les interfaces, pour qu'une même chose se dise partout de la même façon.

use trackstorm_core::*;
use trackstorm_i18n::Lang;

/// De quoi nommer les tâches et les sessions d'un projet, dans une langue.
#[derive(Clone, Copy)]
pub struct Phrases<'a> {
    pub lang: Lang,
    pub project: &'a Project,
}

/// Un événement en clair : « a posé Q3 », puis ses textes, chacun avec son nom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventText {
    pub headline: String,
    pub details: Vec<(String, String)>,
}

pub fn status_text(lang: Lang, status: Status) -> &'static str {
    lang.tr(match status {
        Status::Todo => "status.todo",
        Status::InProgress => "status.in_progress",
        Status::InReview => "status.in_review",
        Status::Done => "status.done",
        Status::Cancelled => "status.cancelled",
    })
}

pub fn presence_text(lang: Lang, presence: Presence) -> &'static str {
    lang.tr(match presence {
        Presence::Active => "presence.active",
        Presence::Silent => "presence.silent",
        Presence::Gone => "presence.gone",
    })
}

pub fn role_text(lang: Lang, role: Role) -> &'static str {
    lang.tr(match role {
        Role::Owner => "role.owner",
        Role::Contributor => "role.contributor",
    })
}

pub fn policy_text(lang: Lang, policy: ClosingPolicy) -> &'static str {
    lang.tr(match policy {
        ClosingPolicy::MainTasks => "policy.main_tasks",
        ClosingPolicy::Human => "policy.human",
        ClosingPolicy::Agent => "policy.agent",
    })
}

/// « il y a 5 min » : juste dans tous les fuseaux, sans avoir à les connaître. Une date un peu dans
/// le futur (horloges décalées) compte comme présente.
pub fn relative_time(lang: Lang, now: Millis, then: Millis) -> String {
    let seconds = now.saturating_sub(then).max(0) / 1000;
    let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
    let (key, n) = match (minutes, hours, days) {
        (0, ..) => return lang.tr("time.now").to_owned(),
        (_, 0, _) => ("time.minutes", minutes),
        (_, _, 0) => ("time.hours", hours),
        (_, _, 1) => return lang.tr("time.yesterday").to_owned(),
        (_, _, 2..=59) => ("time.days", days),
        (_, _, 60..=729) => ("time.months", days / 30),
        _ => ("time.years", days / 365),
    };
    lang.tr_with(key, &[("n", &n.to_string())])
}

fn text_field_key(field: TextField) -> &'static str {
    match field {
        TextField::Name => "field.name",
        TextField::Prefix => "field.prefix",
        TextField::Goal => "field.goal",
        TextField::Label => "field.label",
        TextField::Title => "field.title",
        TextField::Group => "field.group",
        TextField::Description => "field.description",
        TextField::Criterion => "field.criteria",
        TextField::Tag => "field.tag",
        TextField::Scope => "field.scope",
        TextField::Reason => "field.reason",
        TextField::Note => "field.note",
        TextField::NextStep => "field.next_step",
        TextField::Question => "field.question",
        TextField::Option => "field.option",
        TextField::Answer => "field.answer",
        TextField::Decision => "field.decision",
        TextField::Observed => "field.observed",
        TextField::Limits => "field.limits",
        TextField::Link => "field.link",
        TextField::Summary => "field.summary",
        TextField::Comment => "field.comment",
        TextField::Message => "field.message",
        TextField::Caption => "field.caption",
        TextField::Plan => "field.plan",
        TextField::Branch => "field.branch",
    }
}

fn field_key(field: Field) -> &'static str {
    match field {
        Field::Name => "field.name",
        Field::Goal => "field.goal",
        Field::Policy => "field.policy",
        Field::Title => "field.title",
        Field::Group => "field.group",
        Field::Description => "field.description",
        Field::Priority => "field.priority",
        Field::Due => "field.due",
        Field::Parent => "field.parent",
        Field::Closer => "field.closer",
        Field::Tag => "field.tag",
        Field::Criterion => "field.criterion",
        Field::Requires => "field.requires",
        Field::Related => "field.related",
        Field::Repository => "field.repository",
        Field::Branch => "field.branch",
    }
}

impl Phrases<'_> {
    fn tr(&self, key: &'static str) -> String {
        self.lang.tr(key).to_owned()
    }

    fn tr_n(&self, key: &'static str, n: i64) -> String {
        self.lang.tr_with(key, &[("n", &n.to_string())])
    }

    /// « Léa », ou « Agent A (S17) ».
    pub fn author(&self, author: &Author) -> String {
        match author {
            Author::Human(name) => name.clone(),
            Author::Agent(id) => match self.project.session(*id) {
                Some(session) => format!("{} (S{})", session.label, session.number),
                None => self.tr("author.unknown"),
            },
            Author::System => self.tr("author.system"),
        }
    }

    pub fn obstacle(&self, obstacle: Obstacle) -> String {
        let about = |key, id| {
            let task = self.project.task_ref(id);
            self.lang.tr_with(key, &[("task", &task)])
        };
        match obstacle {
            Obstacle::Question(n) => self.tr_n("obstacle.question", n),
            Obstacle::Prerequisite(id) => about("obstacle.prerequisite", id),
            Obstacle::CancelledPrerequisite(id) => about("obstacle.cancelled_prerequisite", id),
            Obstacle::OpenChild(id) => about("obstacle.open_child", id),
            Obstacle::NoCriteria => self.tr("obstacle.no_criteria"),
            Obstacle::MissingEvidence(n) => self.tr_n("obstacle.missing_evidence", n),
        }
    }

    /// Ce qui s'est passé, et quoi faire quand ce n'est pas évident.
    pub fn refusal(&self, refusal: &Refusal) -> String {
        let with = |key, args: &[(&str, &str)]| self.lang.tr_with(key, args);
        match refusal {
            Refusal::UnknownTask => self.tr("refusal.unknown_task"),
            Refusal::UnknownSession => self.tr("refusal.unknown_session"),
            Refusal::UnknownQuestion(n) => self.tr_n("refusal.unknown_question", *n),
            Refusal::UnknownCriterion(n) => self.tr_n("refusal.unknown_criterion", *n),
            Refusal::HumanOnly(_) => self.tr("refusal.human_only"),
            Refusal::NotOwner { owner: None } => self.tr("refusal.no_owner"),
            Refusal::NotOwner { owner: Some(owner) } => {
                with("refusal.not_owner", &[("owner", &self.author(owner))])
            }
            Refusal::AlreadyClaimed {
                owner,
                scope,
                presence,
            } => {
                let no_scope = self.lang.tr("refusal.no_scope");
                let args = [
                    ("owner", self.author(owner)),
                    ("presence", presence_text(self.lang, *presence).to_owned()),
                    (
                        "scope",
                        if scope.is_empty() { no_scope } else { scope }.to_owned(),
                    ),
                ];
                let args = args.each_ref().map(|(name, value)| (*name, value.as_str()));
                with("refusal.already_claimed", &args)
            }
            Refusal::ParticipationLost { by } => {
                with("refusal.participation_lost", &[("by", &self.author(by))])
            }
            Refusal::WrongStatus(status) => with(
                "refusal.wrong_status",
                &[("status", status_text(self.lang, *status))],
            ),
            Refusal::NotReady(obstacles) => {
                let all: Vec<_> = obstacles.iter().map(|o| self.obstacle(*o)).collect();
                with("refusal.not_ready", &[("obstacles", &all.join(" ; "))])
            }
            Refusal::RevisionConflict { current } => {
                self.tr_n("refusal.revision_conflict", *current)
            }
            Refusal::RevisionRequired { current } => {
                self.tr_n("refusal.revision_required", *current)
            }
            Refusal::ReasonRequired => self.tr("refusal.reason_required"),
            Refusal::HandoffRequired => self.tr("refusal.handoff_required"),
            Refusal::Empty(field) => {
                let field = self.lang.tr(text_field_key(*field));
                with("refusal.empty", &[("field", field)])
            }
            Refusal::TooLong { field, max, actual } => with(
                "refusal.too_long",
                &[
                    ("field", self.lang.tr(text_field_key(*field))),
                    ("max", &max.to_string()),
                    ("actual", &actual.to_string()),
                ],
            ),
            Refusal::TooMany { max } => with("refusal.too_many", &[("max", &max.to_string())]),
            Refusal::Cycle(id) => with("refusal.cycle", &[("task", &self.project.task_ref(*id))]),
            Refusal::InvalidDate(date) => with("refusal.invalid_date", &[("date", date)]),
            Refusal::InvalidPrefix => self.tr("refusal.invalid_prefix"),
            Refusal::InvalidRepository => self.tr("refusal.invalid_repository"),
            Refusal::InvalidBranch => self.tr("refusal.invalid_branch"),
            Refusal::QuestionClosed(n) => self.tr_n("refusal.question_closed", *n),
            Refusal::AgentGone => self.tr("refusal.agent_gone"),
            Refusal::InvalidImage => self.tr("refusal.invalid_image"),
            Refusal::UnknownImage(n) => self.tr_n("refusal.unknown_image", *n),
        }
    }

    pub fn event(&self, body: &EventBody) -> EventText {
        let mut details = Vec::new();
        let mut detail = |key: &'static str, text: &str| {
            if !text.is_empty() {
                details.push((self.tr(key), text.to_owned()));
            }
        };
        let headline = match body {
            EventBody::ProjectCreated { name } => {
                detail("field.name", name);
                self.tr("event.project_created")
            }
            // Le plan lui-même ne se lit pas ici : une IA qui parcourt le journal ne l'a pas demandé.
            EventBody::PlanWritten { text, reason } => {
                detail("field.reason", reason);
                self.tr(if text.is_empty() {
                    "event.plan_removed"
                } else {
                    "event.plan_written"
                })
            }
            EventBody::SessionRegistered { .. } => self.tr("event.session_registered"),
            EventBody::TaskCreated { title } => {
                detail("field.title", title);
                self.tr("event.task_created")
            }
            EventBody::Claimed {
                scope,
                from,
                reason,
                branch,
            } => {
                detail("field.scope", scope);
                detail("field.branch", branch);
                detail("field.reason", reason);
                match from {
                    None => self.tr("event.claimed"),
                    Some(from) => self
                        .lang
                        .tr_with("event.claimed_from", &[("from", &self.author(from))]),
                }
            }
            EventBody::Joined { scope } => {
                detail("field.scope", scope);
                self.tr("event.joined")
            }
            EventBody::Assigned { to, from, reason } => {
                detail("field.reason", reason);
                let to = self.author(to);
                match from {
                    None => self.lang.tr_with("event.assigned", &[("to", &to)]),
                    Some(from) => self.lang.tr_with(
                        "event.assigned_from",
                        &[("to", &to), ("from", &self.author(from))],
                    ),
                }
            }
            EventBody::Left { role, handoff } => {
                detail("field.resume_point", handoff);
                self.tr(match role {
                    Role::Owner => "event.left_owner",
                    Role::Contributor => "event.left_contributor",
                })
            }
            EventBody::Progress {
                text,
                next_step,
                corrects,
                images,
            } => {
                detail("field.note", text);
                detail("field.next_step", next_step);
                details.extend(images.iter().map(|image| self.image(image)));
                match corrects {
                    None => self.tr("event.progress"),
                    Some(n) => self.tr_n("event.corrected", *n),
                }
            }
            EventBody::Message { text } => {
                detail("field.message", text);
                self.tr("event.message")
            }
            EventBody::Decision { text, question } => {
                detail("field.decision", text);
                match question {
                    None => self.tr("event.decision"),
                    Some(n) => self.tr_n("event.answered", *n),
                }
            }
            EventBody::QuestionAsked {
                number,
                text,
                options,
                blocking,
            } => {
                detail("field.question", text);
                for option in options {
                    detail("field.option", option);
                }
                let key = if *blocking {
                    "event.question_asked_blocking"
                } else {
                    "event.question_asked"
                };
                self.tr_n(key, *number)
            }
            EventBody::QuestionWithdrawn { number, reason } => {
                detail("field.reason", reason);
                self.tr_n("event.question_withdrawn", *number)
            }
            EventBody::Verified {
                criterion,
                observed,
                limits,
                link,
            } => {
                detail("field.observed", observed);
                detail("field.limits", limits);
                detail("field.link", link);
                self.tr_n("event.verified", *criterion)
            }
            EventBody::Submitted { summary } => {
                detail("field.summary", summary);
                self.tr("event.submitted")
            }
            EventBody::Closed { comment } => {
                detail("field.comment", comment);
                self.tr("event.closed")
            }
            EventBody::SentBack { reason, criteria } => {
                detail("field.reason", reason);
                let numbers: Vec<_> = criteria.iter().map(i64::to_string).collect();
                detail("field.criteria", &numbers.join(", "));
                self.tr("event.sent_back")
            }
            EventBody::Cancelled { reason } => {
                detail("field.reason", reason);
                self.tr("event.cancelled")
            }
            EventBody::Reopened { reason } => {
                detail("field.reason", reason);
                self.tr("event.reopened")
            }
            EventBody::Redacted { places, reason } => {
                detail("field.reason", reason);
                self.tr_n("event.redacted", *places)
            }
            EventBody::ImageRemoved { number, reason } => {
                detail("field.reason", reason);
                self.tr_n("event.image_removed", *number)
            }
            EventBody::TaskChanged { changes, reason }
            | EventBody::ProjectChanged { changes, reason } => {
                detail("field.reason", reason);
                for change in changes {
                    details.push(self.field_change(change));
                }
                self.tr(if matches!(body, EventBody::TaskChanged { .. }) {
                    "event.task_changed"
                } else {
                    "event.project_changed"
                })
            }
        };
        EventText { headline, details }
    }

    /// « Capture 3 », et sa légende.
    fn image(&self, image: &Image) -> (String, String) {
        let mut caption = image.caption.clone();
        if image.removed {
            caption += &format!(" ({})", self.lang.tr("image.removed"));
        }
        (self.tr_n("field.image", image.number), caption)
    }

    /// Nom du champ, et « avant → après ».
    fn field_change(&self, change: &FieldChange) -> (String, String) {
        let number = change.number.unwrap_or_default();
        let name = self.tr_n(field_key(change.field), number);
        let shown = |text: &str| if text.is_empty() { "∅" } else { text }.to_owned();
        let change = format!("{} → {}", shown(&change.before), shown(&change.after));
        (name, change)
    }

    /// Ce qu'on colle dans un client IA pour qu'il continue cette tâche.
    pub fn resume_prompt(&self, task: &Task) -> String {
        let reference = self.project.task_ref(task.id);
        let mut prompt = self.lang.tr_with(
            "resume.prompt",
            &[
                ("task", reference.as_str()),
                ("title", &task.title),
                ("project", &self.project.name),
            ],
        );
        let answered = task.questions.iter().filter_map(|q| Some((q, q.answer()?)));
        let last_answer = answered.max_by_key(|(_, answer)| answer.seq);
        let refused = task.summary.is_some() && task.status == Status::InProgress;
        if let Some((question, _)) = last_answer {
            prompt.push(' ');
            prompt.push_str(&self.tr_n("resume.prompt_answered", question.number));
        }
        if refused {
            prompt.push(' ');
            prompt.push_str(self.lang.tr("resume.prompt_sent_back"));
        }
        prompt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_use_the_largest_useful_unit() {
        let day = 24 * 60 * MINUTE;
        let text = |elapsed| relative_time(Lang::Fr, 1_000 * day, 1_000 * day - elapsed);
        assert_eq!(text(-5_000), "à l’instant");
        assert_eq!(text(59_000), "à l’instant");
        assert_eq!(text(5 * MINUTE), "il y a 5 min");
        assert_eq!(text(3 * 60 * MINUTE), "il y a 3 h");
        assert_eq!(text(day), "hier");
        assert_eq!(text(12 * day), "il y a 12 jours");
        assert_eq!(text(90 * day), "il y a 3 mois");
        assert_eq!(text(800 * day), "il y a 2 ans");
    }

    #[test]
    fn every_kind_of_event_and_refusal_is_said_in_words() {
        let (project, _) = create_project("P", "P", "", "Léa", 0).unwrap();
        let lea = Author::Human("Léa".into());
        let text = || "Texte".to_owned();
        let events = [
            EventBody::Claimed {
                scope: text(),
                from: Some(lea.clone()),
                reason: text(),
                branch: "p-1".into(),
            },
            EventBody::Decision {
                text: text(),
                question: Some(3),
            },
            EventBody::TaskChanged {
                changes: vec![FieldChange {
                    field: Field::Criterion,
                    number: Some(2),
                    before: String::new(),
                    after: text(),
                }],
                reason: String::new(),
            },
            EventBody::Redacted {
                places: 2,
                reason: String::new(),
            },
            EventBody::Progress {
                text: text(),
                next_step: String::new(),
                corrects: None,
                images: vec![Image {
                    number: 3,
                    caption: "L'accueil".into(),
                    format: ImageFormat::Png,
                    width: 1,
                    height: 1,
                    bytes: 1,
                    removed: true,
                }],
            },
            EventBody::Message { text: text() },
            EventBody::ImageRemoved {
                number: 3,
                reason: text(),
            },
            EventBody::PlanWritten {
                text: "Le plan entier".into(),
                reason: text(),
            },
            EventBody::PlanWritten {
                text: String::new(),
                reason: String::new(),
            },
        ];
        let refusals = [
            Refusal::AlreadyClaimed {
                owner: lea.clone(),
                scope: String::new(),
                presence: Presence::Active,
            },
            Refusal::NotReady(vec![Obstacle::Question(1), Obstacle::NoCriteria]),
            Refusal::TooLong {
                field: TextField::Note,
                max: 1,
                actual: 2,
            },
            Refusal::AgentGone,
            Refusal::InvalidImage,
            Refusal::UnknownImage(3),
            Refusal::InvalidRepository,
            Refusal::InvalidBranch,
        ];
        for lang in Lang::ALL {
            let phrases = Phrases {
                lang,
                project: &project,
            };
            let said = events.iter().map(|e| format!("{:?}", phrases.event(e)));
            let said: Vec<_> = said
                .chain(refusals.iter().map(|r| phrases.refusal(r)))
                .collect();
            for text in said {
                // Ni clé inconnue, ni valeur oubliée.
                assert!(
                    !text.contains("event.") && !text.contains("field."),
                    "{text}"
                );
                assert!(!text.replace("EventText {", "").contains('{'), "{text}");
            }
        }
        let phrases = Phrases {
            lang: Lang::Fr,
            project: &project,
        };
        let changed = phrases.event(&events[2]);
        assert_eq!(
            changed.details,
            [("Point à vérifier 2".into(), "∅ → Texte".into())]
        );
        let report = phrases.event(&events[4]);
        let capture = ("Capture 3".into(), "L'accueil (retirée)".into());
        assert_eq!(report.details[1], capture);
        // Une IA lit le journal sans avoir demandé le plan : il n'y est pas.
        let plan = phrases.event(&events[7]);
        assert_eq!(plan.headline, "a écrit le plan du projet");
        assert_eq!(plan.details, [("Motif".into(), "Texte".into())]);
        assert_eq!(
            phrases.refusal(&refusals[1]),
            "Pas encore possible : la question Q1 attend sa réponse ; la tâche n’a aucun point à vérifier."
        );
    }
}
