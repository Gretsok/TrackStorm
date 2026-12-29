//! Mise en lignes : groupe, filtre et trie les tâches d'un projet. Aucun dessin ici, tout se teste
//! sans fenêtre. Linéaire en nombre de tâches, au tri près.

use crate::snapshot::Snapshot;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};
use trackstorm_core::{Author, Event, Millis, Phase, Priority, Project, Seq, Task, TaskId, fold};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    #[default]
    Sheet,
    Board,
    Feed,
    Plan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    #[default]
    Group,
    Phase,
    Owner,
}

/// Colonnes après le nom, dans leur ordre à l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Title,
    Phase,
    Owner,
    /// Seulement si le projet a un dépôt Git.
    Branch,
    News,
    Priority,
    Progress,
    Images,
    Due,
    Reference,
}

impl Column {
    /// Sans le nom, toujours montré.
    pub const OPTIONAL: [Self; 9] = [
        Self::Phase,
        Self::Owner,
        Self::Branch,
        Self::News,
        Self::Priority,
        Self::Progress,
        Self::Images,
        Self::Due,
        Self::Reference,
    ];

    /// Celles qui ont un sens pour ce projet.
    pub fn of(project: &Project) -> impl Iterator<Item = Self> {
        let git = project.repository().is_some();
        let all = Self::OPTIONAL.into_iter();
        all.filter(move |column| git || *column != Self::Branch)
    }
}

/// Une échéance, comparée à aujourd'hui.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DueFilter {
    Late,
    /// D'ici sept jours, retards compris.
    Soon,
    None,
}

/// Ce qu'on garde à l'écran. Dans une même liste, l'un ou l'autre suffit ; entre les listes, il
/// faut tout à la fois. Une liste vide ne filtre rien.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub phases: BTreeSet<Phase>,
    /// `None` : les tâches sans responsable.
    #[serde(with = "owners")]
    pub owners: BTreeSet<Option<Author>>,
    pub priorities: BTreeSet<Priority>,
    pub tags: BTreeSet<String>,
    pub due: BTreeSet<DueFilter>,
    /// La recherche ne dure que le temps de la fenêtre.
    #[serde(skip)]
    pub text: String,
}

/// TOML ne sait pas dire « rien » dans une liste.
mod owners {
    use super::*;
    use serde::{Deserializer, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Saved {
        nobody: bool,
        who: Vec<Author>,
    }

    pub fn serialize<S: Serializer>(
        all: &BTreeSet<Option<Author>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let who = all.iter().flatten().cloned().collect();
        let nobody = all.contains(&None);
        Saved { nobody, who }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeSet<Option<Author>>, D::Error> {
        let saved = Saved::deserialize(d)?;
        let who = saved.who.into_iter().map(Some);
        Ok(who.chain(saved.nobody.then_some(None)).collect())
    }
}

impl Filter {
    /// Nombre de choix cochés, recherche non comprise.
    pub fn count(&self) -> usize {
        self.phases.len()
            + self.owners.len()
            + self.priorities.len()
            + self.tags.len()
            + self.due.len()
    }

    pub fn is_active(&self) -> bool {
        self.count() > 0 || !self.text.trim().is_empty()
    }
}

/// La façon de regarder un projet ; gardée d'un lancement à l'autre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub tab: Tab,
    pub group_by: GroupBy,
    /// Colonne de tri, et sens : `true` du plus petit au plus grand.
    pub sort: Option<(Column, bool)>,
    pub hidden: BTreeSet<Column>,
    /// Largeurs choisies à la souris.
    pub widths: BTreeMap<Column, u16>,
    /// Groupes repliés, par leur clé.
    pub closed: BTreeSet<String>,
    #[serde(skip)]
    pub open_tasks: HashSet<TaskId>,
    pub filter: Filter,
    /// Dernier événement montré quand on a quitté ce projet : l'activité dit ce qui est arrivé
    /// depuis. Zéro : jamais visité.
    pub visited: Seq,
}

impl Default for View {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            group_by: GroupBy::default(),
            sort: None,
            // Le numéro sert surtout aux IA ; la fiche le montre, et on peut remettre la colonne.
            hidden: BTreeSet::from([Column::Reference]),
            widths: BTreeMap::new(),
            closed: BTreeSet::new(),
            open_tasks: HashSet::new(),
            filter: Filter::default(),
            visited: 0,
        }
    }
}

impl View {
    pub fn clear_filter(&mut self) {
        self.filter = Filter::default();
    }
}

/// Ce qui rassemble les tâches d'une bande.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BandKind {
    /// Vide : les tâches sans groupe.
    Group(String),
    Phase(Phase),
    Owner(Option<Author>),
}

impl BandKind {
    /// Clé stable, écrite dans les réglages et utile aux animations.
    pub fn key(&self) -> String {
        match self {
            Self::Group(name) => format!("g:{name}"),
            Self::Phase(phase) => format!("p:{phase:?}"),
            Self::Owner(who) => format!("o:{who:?}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Band {
        kind: BandKind,
        /// Tâches principales de la bande, avant tout filtre.
        count: usize,
        /// Points vérifiés et points en tout.
        points: (usize, usize),
        closed: bool,
    },
    Task {
        id: TaskId,
        /// Numéro de ligne, à partir de 1.
        line: usize,
        child: bool,
        children: usize,
        open: bool,
    },
    /// « Ajouter une tâche ».
    Add(BandKind),
}

/// Date du jour et heure : ce que la mise en lignes doit savoir du présent.
#[derive(Clone, Debug)]
pub struct Moment {
    pub now: Millis,
    /// `AAAA-MM-JJ`, à l'heure locale. Une date ISO se compare comme un texte.
    pub today: String,
    pub in_a_week: String,
}

pub struct Sieve<'a> {
    snapshot: &'a Snapshot,
    filter: &'a Filter,
    moment: &'a Moment,
    text: String,
    /// Groupes et responsables déjà comparés au texte cherché : ils reviennent de tâche en tâche.
    known: RefCell<HashMap<String, bool>>,
}

impl<'a> Sieve<'a> {
    pub fn new(snapshot: &'a Snapshot, filter: &'a Filter, moment: &'a Moment) -> Self {
        Self {
            snapshot,
            filter,
            moment,
            text: fold(filter.text.trim()),
            known: RefCell::default(),
        }
    }

    pub fn keeps(&self, task: &Task) -> bool {
        let f = self.filter;
        let project = &self.snapshot.project;
        let one_of = |empty: bool, found: bool| empty || found;
        let phase = || project.phase(task, self.moment.now);
        let owner = || task.last_owner().cloned();
        one_of(f.phases.is_empty(), f.phases.contains(&phase()))
            && one_of(f.owners.is_empty(), f.owners.contains(&owner()))
            && one_of(
                f.priorities.is_empty(),
                f.priorities.contains(&task.priority),
            )
            && one_of(f.tags.is_empty(), !f.tags.is_disjoint(&task.tags))
            && one_of(f.due.is_empty(), f.due.iter().any(|d| self.due(task, *d)))
            && (self.text.is_empty() || self.finds(task))
    }

    fn due(&self, task: &Task, wanted: DueFilter) -> bool {
        match (&task.due, wanted) {
            (None, DueFilter::None) => true,
            (Some(due), DueFilter::Late) => task.status.is_open() && *due < self.moment.today,
            (Some(due), DueFilter::Soon) => task.status.is_open() && *due <= self.moment.in_a_week,
            _ => false,
        }
    }

    fn finds(&self, task: &Task) -> bool {
        let project = &self.snapshot.project;
        let has = |text: &str| fold(text).contains(&self.text);
        let known = |text: &str| {
            let mut known = self.known.borrow_mut();
            if let Some(found) = known.get(text) {
                return *found;
            }
            let found = has(text);
            known.insert(text.to_owned(), found);
            found
        };
        has(&task.title)
            || has(&project.task_ref(task.id))
            || known(project.group_of(task))
            || project.repository().is_some() && has(project.branch_of(task))
            || task.tags.iter().any(|t| has(t))
            || has(&task.description)
            || task
                .last_owner()
                .is_some_and(|w| known(&self.snapshot.short_name(w)))
            || task.last_report.as_ref().is_some_and(|r| has(&r.text))
    }
}

/// Les lignes de la feuille, de haut en bas.
pub fn sheet(snapshot: &Snapshot, view: &View, moment: &Moment) -> Vec<Row> {
    let project = &snapshot.project;
    let sieve = Sieve::new(snapshot, &view.filter, moment);
    let filtering = view.filter.is_active();
    let mut children: HashMap<TaskId, Vec<&Task>> = HashMap::new();
    let mut tops: Vec<&Task> = Vec::new();
    for task in project.all_tasks() {
        match task.parent {
            Some(parent) => children.entry(parent).or_default().push(task),
            None => tops.push(task),
        }
    }
    tops.sort_by_key(|t| t.number);
    let mut bands: Vec<(BandKind, Vec<&Task>)> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for task in tops {
        let kind = band_of(snapshot, view.group_by, task, moment.now);
        let at = *place.entry(kind.key()).or_insert_with(|| {
            bands.push((kind, Vec::new()));
            bands.len() - 1
        });
        bands[at].1.push(task);
    }
    match view.group_by {
        // Dans l'ordre où les groupes sont nés ; les tâches sans groupe ferment la marche.
        GroupBy::Group => bands.sort_by_key(|(k, _)| *k == BandKind::Group(String::new())),
        GroupBy::Phase => bands.sort_by(|a, b| a.0.cmp(&b.0)),
        GroupBy::Owner => bands.sort_by_cached_key(|(k, _)| match k {
            BandKind::Owner(Some(who)) => (false, fold(&snapshot.short_name(who))),
            _ => (true, String::new()),
        }),
    }
    let none = Vec::new();
    let mut rows = Vec::new();
    let mut line = 0;
    for (kind, tasks) in bands {
        let count = tasks.len();
        let points = tasks.iter().fold((0, 0), |(ok, all), task| {
            let (done, total) = task.progress();
            (ok + done, all + total)
        });
        let below = |task: &Task| children.get(&task.id).unwrap_or(&none);
        let mut kept: Vec<_> = tasks
            .into_iter()
            .filter(|t| !filtering || sieve.keeps(t) || below(t).iter().any(|c| sieve.keeps(c)))
            .collect();
        if kept.is_empty() {
            continue;
        }
        sort(snapshot, view.sort, moment.now, &mut kept);
        let closed = view.closed.contains(&kind.key());
        rows.push(Row::Band {
            kind: kind.clone(),
            count,
            points,
            closed,
        });
        if closed {
            continue;
        }
        for task in kept {
            let mut inside = below(task).clone();
            let open = !inside.is_empty() && (filtering || view.open_tasks.contains(&task.id));
            line += 1;
            rows.push(Row::Task {
                id: task.id,
                line,
                child: false,
                children: inside.len(),
                open,
            });
            if open {
                inside.retain(|t| !filtering || sieve.keeps(t));
                inside.sort_by_key(|t| t.number);
                sort(snapshot, view.sort, moment.now, &mut inside);
                for child in inside {
                    line += 1;
                    rows.push(Row::Task {
                        id: child.id,
                        line,
                        child: true,
                        children: 0,
                        open: false,
                    });
                }
            }
        }
        // Une tâche créée doit apparaître là où on l'écrit : pas sous un filtre, ni dans un état
        // qui se gagne en travaillant.
        let can_add = matches!(
            &kind,
            BandKind::Group(_) | BandKind::Phase(Phase::Todo) | BandKind::Owner(None)
        );
        if can_add && !filtering {
            rows.push(Row::Add(kind));
        }
    }
    rows
}

fn band_of(snapshot: &Snapshot, by: GroupBy, task: &Task, now: Millis) -> BandKind {
    match by {
        GroupBy::Group => BandKind::Group(snapshot.project.group_of(task).to_owned()),
        GroupBy::Phase => BandKind::Phase(snapshot.project.phase(task, now)),
        GroupBy::Owner => BandKind::Owner(task.last_owner().cloned()),
    }
}

fn sort(snapshot: &Snapshot, by: Option<(Column, bool)>, now: Millis, tasks: &mut Vec<&Task>) {
    let Some((column, up)) = by else { return };
    let project = &snapshot.project;
    // Un vide se range à la fin dans les deux sens : on trie pour voir ce qui est rempli.
    let key = |t: &Task| -> (bool, i64, String) {
        let number = |n: i64| (false, n, String::new());
        let text = |s: &str| (s.is_empty(), 0, fold(s));
        match column {
            Column::Title => text(&t.title),
            Column::Phase => number(project.phase(t, now) as i64),
            Column::Owner => text(
                &t.last_owner()
                    .map_or(String::new(), |w| snapshot.short_name(w)),
            ),
            Column::Branch => text(project.branch_of(t)),
            Column::News => number(snapshot.latest(t.id).map_or(t.updated_at, |e: &Event| e.at)),
            Column::Priority => number(t.priority as i64),
            Column::Progress => match t.progress() {
                (_, 0) => (true, 0, String::new()),
                (ok, all) => number((ok * 1000 / all) as i64),
            },
            Column::Images => number(snapshot.images(t.id).len() as i64),
            Column::Due => (t.due.is_none(), 0, t.due.clone().unwrap_or_default()),
            Column::Reference => number(t.number),
        }
    };
    let mut keyed: Vec<_> = tasks.drain(..).map(|t| (key(t), t)).collect();
    keyed.sort_by(|((empty_a, na, ta), a), ((empty_b, nb, tb), b)| {
        let order = (na, ta).cmp(&(nb, tb));
        empty_a
            .cmp(empty_b)
            .then(if up { order } else { order.reverse() })
            .then(a.number.cmp(&b.number))
    });
    tasks.extend(keyed.into_iter().map(|(_, t)| t));
}

/// Les colonnes du Kanban.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Todo,
    InProgress,
    Waiting,
    Done,
}

impl Lane {
    pub const ALL: [Self; 4] = [Self::Todo, Self::InProgress, Self::Waiting, Self::Done];

    pub fn holds(self, phase: Phase) -> bool {
        match self {
            Self::Todo => phase == Phase::Todo,
            Self::InProgress => phase == Phase::InProgress,
            Self::Waiting => phase.is_waiting(),
            // Une tâche annulée n'a rien à faire parmi ce qui est fait.
            Self::Done => phase == Phase::Done,
        }
    }
}

/// Les tâches principales de chaque colonne : la plus pressée d'abord, la plus récemment finie en
/// tête des terminées.
pub fn board(snapshot: &Snapshot, view: &View, moment: &Moment) -> [Vec<TaskId>; 4] {
    let project = &snapshot.project;
    let sieve = Sieve::new(snapshot, &view.filter, moment);
    let tops: Vec<_> = project
        .all_tasks()
        .filter(|t| t.parent.is_none() && sieve.keeps(t))
        .map(|t| (project.phase(t, moment.now), t))
        .collect();
    Lane::ALL.map(|lane| {
        let mut inside: Vec<_> = tops.iter().filter(|(p, _)| lane.holds(*p)).collect();
        if lane == Lane::Done {
            inside.sort_by_key(|(_, t)| (std::cmp::Reverse(t.closed_at), t.number));
        } else {
            inside.sort_by_key(|(p, t)| (*p, t.priority, t.number));
        }
        inside.into_iter().map(|(_, t)| t.id).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use trackstorm_core::{
        Actor, Command, NewSession, NewTask, Project, Target, create_project, execute,
    };

    const NOW: Millis = 1_800_000_000_000;

    fn moment() -> Moment {
        Moment {
            now: NOW,
            today: "2027-01-15".into(),
            in_a_week: "2027-01-22".into(),
        }
    }

    struct Fixture {
        project: Project,
        events: Vec<Event>,
    }

    impl Fixture {
        fn new() -> Self {
            let (project, event) = create_project("Essai", "E", "", "Ana", NOW).unwrap();
            Self {
                project,
                events: vec![event],
            }
        }

        fn run(&mut self, by: &Actor, command: Command) {
            let out = execute(&self.project, by, &command, NOW).unwrap();
            self.project = out.project;
            self.events.extend(out.events);
        }

        fn snapshot(&self) -> Snapshot {
            Snapshot::new(self.project.clone(), self.events.clone())
        }

        fn id(&self, number: i64) -> TaskId {
            self.project.task_by_number(number).unwrap().id
        }
    }

    fn task(title: &str, group: &str) -> NewTask {
        NewTask {
            title: title.into(),
            group: group.into(),
            criteria: vec!["Marche".into()],
            ..NewTask::default()
        }
    }

    /// Trois groupes ; E-2 a deux sous-tâches ; un agent tient E-2.
    fn sample() -> Fixture {
        let ana = Actor::Human("Ana".into());
        let mut f = Fixture::new();
        f.run(
            &ana,
            Command::RegisterSession(NewSession {
                label: "Base".into(),
                opened_by: "Ana".into(),
                ..NewSession::default()
            }),
        );
        f.run(
            &ana,
            Command::CreateTasks(vec![
                task("Écran", "Design"),
                task("Entrepôt", "Code"),
                NewTask {
                    parent: Some(Target::InBatch(1)),
                    ..task("Lire", "")
                },
                NewTask {
                    parent: Some(Target::InBatch(1)),
                    ..task("Écrire", "")
                },
                NewTask {
                    due: Some("2027-01-02".into()),
                    priority: Priority::P0,
                    ..task("Sans groupe", "")
                },
                NewTask {
                    due: Some("2027-01-20".into()),
                    tags: vec!["web".into()],
                    ..task("Couleurs", "Design")
                },
            ]),
        );
        let agent = Actor::Agent(f.project.session_by_number(1).unwrap().id);
        let (scope, reason) = (String::new(), String::new());
        let task = f.id(2);
        f.run(
            &agent,
            Command::Claim {
                task,
                scope,
                reason,
                branch: String::new(),
            },
        );
        f
    }

    /// « # » pour une bande, « + » pour une ligne d'ajout, « > » pour une sous-tâche.
    fn shown(f: &Fixture, view: &View) -> Vec<String> {
        let snapshot = f.snapshot();
        let title = |id: &TaskId| snapshot.project.task(*id).unwrap().title.clone();
        sheet(&snapshot, view, &moment())
            .iter()
            .map(|row| match row {
                Row::Band { kind, count, .. } => match kind {
                    BandKind::Group(name) => format!("# {name} {count}"),
                    BandKind::Phase(phase) => format!("# {phase:?} {count}"),
                    BandKind::Owner(who) => {
                        let name = who.as_ref().map(|w| snapshot.short_name(w));
                        format!("# {} {count}", name.unwrap_or("personne".into()))
                    }
                },
                Row::Task { id, child, .. } => {
                    format!("{}{}", if *child { "> " } else { "" }, title(id))
                }
                Row::Add(_) => "+".into(),
            })
            .collect()
    }

    fn view(change: impl FnOnce(&mut View)) -> View {
        let mut view = View::default();
        change(&mut view);
        view
    }

    #[test]
    fn groups_keep_their_birth_order_and_the_rest_comes_last() {
        assert_eq!(
            shown(&sample(), &View::default()),
            [
                "# Design 2",
                "Écran",
                "Couleurs",
                "+",
                "# Code 1",
                "Entrepôt",
                "+",
                "#  1",
                "Sans groupe",
                "+"
            ]
        );
    }

    #[test]
    fn an_open_task_shows_its_children_and_a_closed_band_hides_everything() {
        let f = sample();
        let view = view(|v| {
            v.open_tasks.insert(f.id(2));
            v.closed.insert("g:Design".into());
        });
        assert_eq!(
            shown(&f, &view),
            [
                "# Design 2",
                "# Code 1",
                "Entrepôt",
                "> Lire",
                "> Écrire",
                "+",
                "#  1",
                "Sans groupe",
                "+"
            ]
        );
    }

    #[test]
    fn a_parent_stays_when_only_a_child_matches() {
        let view = view(|v| v.filter.text = "LIRE".into());
        assert_eq!(shown(&sample(), &view), ["# Code 1", "Entrepôt", "> Lire"]);
    }

    #[test]
    fn choices_of_one_list_add_up_and_lists_combine() {
        let f = sample();
        let by_phase = view(|v| {
            v.filter.phases = [Phase::InProgress, Phase::Todo].into();
        });
        assert_eq!(shown(&f, &by_phase).len(), 3 + 4 + 2);
        let both = view(|v| {
            v.filter.phases = [Phase::Todo].into();
            v.filter.priorities = [Priority::P0].into();
        });
        assert_eq!(shown(&f, &both), ["#  1", "Sans groupe"]);
        let agent = Author::Agent(f.project.session_by_number(1).unwrap().id);
        let mine = view(|v| v.filter.owners = [Some(agent.clone())].into());
        assert_eq!(shown(&f, &mine), ["# Code 1", "Entrepôt"]);
        let nobody = view(|v| {
            v.filter.owners = [None].into();
            v.filter.tags = ["web".to_owned()].into();
        });
        assert_eq!(shown(&f, &nobody), ["# Design 2", "Couleurs"]);
    }

    #[test]
    fn due_dates_filter_against_today() {
        let f = sample();
        let due = |d| shown(&f, &view(|v| v.filter.due = [d].into()));
        assert_eq!(due(DueFilter::Late), ["#  1", "Sans groupe"]);
        assert_eq!(
            due(DueFilter::Soon),
            ["# Design 2", "Couleurs", "#  1", "Sans groupe"]
        );
        assert_eq!(due(DueFilter::None).len(), 6);
    }

    #[test]
    fn sorting_leaves_empty_cells_at_the_end_both_ways() {
        let f = sample();
        let by = |up| {
            shown(
                &f,
                &view(|v| {
                    v.sort = Some((Column::Due, up));
                    v.group_by = GroupBy::Phase;
                }),
            )
        };
        assert_eq!(by(true)[3..6], ["Sans groupe", "Couleurs", "Écran"]);
        assert_eq!(by(false)[3..6], ["Couleurs", "Sans groupe", "Écran"]);
    }

    #[test]
    fn grouping_by_phase_puts_what_moves_first() {
        let by_phase = view(|v| v.group_by = GroupBy::Phase);
        let rows = shown(&sample(), &by_phase);
        assert_eq!(rows[0], "# InProgress 1");
        assert_eq!(rows[2], "# Todo 3", "on n'ajoute rien dans « En cours »");
        assert_eq!(rows.last().unwrap(), "+");
        let by_owner = view(|v| v.group_by = GroupBy::Owner);
        assert_eq!(shown(&sample(), &by_owner)[0], "# Base 1");
    }

    #[test]
    fn the_board_puts_each_task_in_one_lane() {
        let f = sample();
        let snapshot = f.snapshot();
        let lanes = board(&snapshot, &View::default(), &moment());
        assert_eq!(lanes.each_ref().map(Vec::len), [3, 1, 0, 0]);
        assert_eq!(lanes[0][0], f.id(5), "la plus pressée d'abord");
        let narrow = view(|v| v.filter.text = "couleurs".into());
        assert_eq!(board(&snapshot, &narrow, &moment())[0], [f.id(6)]);
    }

    #[test]
    fn a_view_survives_its_trip_through_the_settings() {
        let view = view(|v| {
            v.sort = Some((Column::Due, false));
            v.widths.insert(Column::Title, 300);
            v.closed.insert("g:Design".into());
            v.filter.owners = [None, Some(Author::Human("Ana".into()))].into();
            v.filter.phases = [Phase::Review].into();
        });
        let text = toml::to_string(&view).unwrap();
        assert_eq!(toml::from_str::<View>(&text).unwrap(), view, "{text}");
    }

    #[test]
    fn ten_thousand_tasks_line_up_quickly() {
        let mut f = Fixture::new();
        let ana = Actor::Human("Ana".into());
        for lot in 0..200 {
            let tasks = (0..50).map(|i| task(&format!("Tâche {lot} {i}"), &format!("G{}", i % 7)));
            f.run(&ana, Command::CreateTasks(tasks.collect()));
        }
        let snapshot = f.snapshot();
        let view = view(|v| {
            v.sort = Some((Column::Title, true));
            v.filter.text = "tache".into();
        });
        let start = std::time::Instant::now();
        assert_eq!(sheet(&snapshot, &view, &moment()).len(), 10_007);
        // Large : le banc de mesure, en version optimisée, est ailleurs.
        assert!(start.elapsed().as_millis() < 2_000, "{:?}", start.elapsed());
    }
}
