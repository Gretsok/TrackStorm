//! Le fil GitHub : demande où en sont les branches du projet affiché, sans jamais faire attendre la
//! fenêtre. L'accès vient de GitHub CLI, sur ce poste : rien n'en entre dans le projet.

use crate::snapshot::{Slot, Snapshot};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use trackstorm_core::{Project, Seq, github_repository};
use trackstorm_git::{Access, BranchState, Branches};

/// Au-delà, une vieille branche ne vaut pas la question.
const MOST_BRANCHES: usize = 100;

type AskBranches = Box<dyn Fn(&str, &[String]) -> Result<Branches, Access> + Send>;
type FindRepository = Box<dyn Fn(&Path) -> Option<String> + Send>;

/// Ce que ce poste sait de Git et de GitHub. Les tests y mettent leurs réponses : ni réseau, ni
/// compte.
pub struct Git {
    pub branches: AskBranches,
    /// Le dépôt où se trouve un dossier.
    pub repository_of: FindRepository,
    /// Entre deux demandes sur le même projet.
    pub every: Duration,
}

impl Default for Git {
    fn default() -> Self {
        Self {
            branches: Box::new(trackstorm_git::branches),
            repository_of: Box::new(trackstorm_git::repository_of),
            every: Duration::from_secs(60),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Branches {
        slot: Slot,
        repository: String,
        names: Vec<String>,
    },
    Repository {
        slot: Slot,
        folder: PathBuf,
    },
}

pub enum News {
    Branches {
        slot: Slot,
        repository: String,
        found: Result<Branches, Access>,
    },
    Repository {
        slot: Slot,
        found: Option<String>,
    },
}

pub struct GitHub {
    requests: Sender<Request>,
    news: Receiver<News>,
    every: Duration,
}

impl GitHub {
    /// `wake` prévient l'interface qu'une réponse est arrivée.
    pub fn start(git: Git, wake: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = mpsc::channel();
        let (outbox, news) = mpsc::channel();
        let every = git.every;
        let run = move || {
            for request in inbox {
                let news = match request {
                    Request::Branches {
                        slot,
                        repository,
                        names,
                    } => News::Branches {
                        found: (git.branches)(&repository, &names),
                        slot,
                        repository,
                    },
                    Request::Repository { slot, folder } => News::Repository {
                        slot,
                        found: (git.repository_of)(&folder),
                    },
                };
                if outbox.send(news).is_err() {
                    return;
                }
                wake();
            }
        };
        // Sans ce fil, il ne manque que l'état des branches. On ne l'attend pas en fermant : GitHub
        // peut mettre longtemps à répondre.
        let _ = std::thread::Builder::new()
            .name("trackstorm-github".into())
            .spawn(run);
        Self {
            requests,
            news,
            every,
        }
    }

    pub fn ask(&self, request: Request) {
        let _ = self.requests.send(request);
    }

    pub fn try_next(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    pub fn every(&self) -> Duration {
        self.every
    }
}

/// Ce qu'on sait des branches d'un projet.
#[derive(Default)]
pub struct Watched {
    /// Le dépôt et les branches de la dernière demande.
    repository: String,
    names: Vec<String>,
    /// Le dernier événement du projet qu'on a regardé.
    seen: Seq,
    next: Option<Instant>,
    waiting: bool,
    /// La dernière réponse ; `None` : aucune encore.
    answer: Option<Result<(), Access>>,
    branches: Branches,
}

impl Watched {
    /// La demande à faire, s'il en faut une : une branche nouvelle, ou une réponse trop vieille.
    pub fn next_request(
        &mut self,
        slot: Slot,
        snapshot: &Snapshot,
        every: Duration,
    ) -> Option<Request> {
        let repository = snapshot.project.repository().unwrap_or_default();
        if repository != self.repository {
            *self = Self {
                repository: repository.to_owned(),
                ..Self::default()
            };
        }
        github_repository(repository)?;
        let seen = snapshot.project.last_seq;
        let now = Instant::now();
        let due = self.next.is_none_or(|at| now >= at);
        if self.waiting || !due && seen == self.seen {
            return None;
        }
        self.seen = seen;
        let names = branches_to_ask(&snapshot.project);
        if !due && names == self.names {
            return None;
        }
        self.names.clone_from(&names);
        self.waiting = true;
        self.next = Some(now + every);
        Some(Request::Branches {
            slot,
            repository: self.repository.clone(),
            names,
        })
    }

    pub fn receive(&mut self, repository: &str, found: Result<Branches, Access>) {
        // Le projet a pu changer de dépôt pendant ce temps.
        if repository != self.repository {
            return;
        }
        self.waiting = false;
        self.answer = Some(match found {
            Ok(branches) => {
                self.branches = branches;
                Ok(())
            }
            Err(access) => {
                // Hors ligne, ce qu'on savait vaut encore.
                if access != Access::Unreachable {
                    self.branches.clear();
                }
                Err(access)
            }
        });
    }

    /// Redemande tout de suite.
    pub fn ask_again(&mut self) {
        self.next = None;
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    pub fn answer(&self) -> Option<Result<(), Access>> {
        self.answer
    }

    /// Ce que la personne peut régler sur ce poste pour voir ses branches.
    pub fn to_connect(&self) -> Option<Access> {
        let access = self.answer?.err()?;
        (access != Access::Unreachable).then_some(access)
    }

    pub fn state(&self, branch: &str) -> Option<&BranchState> {
        self.branches.get(branch)
    }
}

/// Les branches des tâches ouvertes d'abord, puis des plus récentes.
fn branches_to_ask(project: &Project) -> Vec<String> {
    let mut tasks: Vec<_> = project
        .all_tasks()
        .filter(|t| !t.branch.is_empty())
        .collect();
    tasks.sort_by_key(|t| (!t.status.is_open(), std::cmp::Reverse(t.updated_at)));
    let mut seen = HashSet::new();
    let names = tasks.into_iter().map(|t| t.branch.as_str());
    let names = names.filter(|name| seen.insert(*name)).take(MOST_BRANCHES);
    let mut names: Vec<_> = names.map(str::to_owned).collect();
    // Dans un ordre stable : une tâche qui bouge ne vaut pas une nouvelle demande.
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use trackstorm_core::{Actor, Command, NewTask, TaskPatch, create_project, execute};

    const EVERY: Duration = Duration::from_secs(3_600);

    fn change(project: &Project, command: Command) -> Project {
        let ana = Actor::Human("Ana".into());
        execute(project, &ana, &command, 1).unwrap().project
    }

    fn project(repository: &str) -> Project {
        let (project, _) = create_project("Essai", "E", "", "Ana", 0).unwrap();
        let task = |title: &str| NewTask {
            title: title.into(),
            ..NewTask::default()
        };
        let project = change(
            &project,
            Command::CreateTasks(vec![task("Un"), task("Deux")]),
        );
        change(
            &project,
            Command::LinkRepository {
                repository: repository.into(),
            },
        )
    }

    fn with_branch(project: &Project, number: i64, branch: &str) -> Project {
        let task = project.task_by_number(number).unwrap().id;
        let patch = TaskPatch {
            branch: Some(branch.into()),
            ..TaskPatch::default()
        };
        change(
            project,
            Command::UpdateTask {
                task,
                patch,
                expected: None,
                reason: String::new(),
            },
        )
    }

    fn shown(project: &Project) -> Snapshot {
        Snapshot::new(project.clone(), [])
    }

    #[test]
    fn github_is_asked_once_until_a_branch_appears() {
        let first = with_branch(&project("exemple/relais"), 1, "e-1-un");
        let snapshot = shown(&first);
        let mut watched = Watched::default();
        let repository = "https://github.com/exemple/relais";
        let asked = watched.next_request(1, &snapshot, EVERY);
        let request = |names: &[&str]| {
            Some(Request::Branches {
                slot: 1,
                repository: repository.into(),
                names: names.iter().map(|n| (*n).to_owned()).collect(),
            })
        };
        assert_eq!(asked, request(&["e-1-un"]));
        // Une seule question à la fois, et rien de plus tant que rien ne change.
        assert_eq!(watched.next_request(1, &snapshot, EVERY), None);
        watched.receive(repository, Ok(Branches::new()));
        assert_eq!(watched.next_request(1, &snapshot, EVERY), None);
        assert_eq!(watched.next_request(1, &shown(&first), EVERY), None);
        let second = shown(&with_branch(&first, 2, "autre"));
        let asked = watched.next_request(1, &second, EVERY);
        assert_eq!(asked, request(&["autre", "e-1-un"]));
        watched.receive(repository, Ok(Branches::new()));
        watched.ask_again();
        assert!(watched.next_request(1, &second, EVERY).is_some());
    }

    #[test]
    fn only_a_github_repository_is_asked_about() {
        for repository in ["", "relais", "https://gitlab.com/exemple/relais"] {
            let snapshot = if repository.is_empty() {
                shown(&create_project("Essai", "E", "", "Ana", 0).unwrap().0)
            } else {
                shown(&project(repository))
            };
            let mut watched = Watched::default();
            assert_eq!(watched.next_request(1, &snapshot, EVERY), None);
            assert_eq!(watched.to_connect(), None);
        }
    }

    #[test]
    fn being_offline_forgets_nothing() {
        let snapshot = shown(&with_branch(&project("exemple/relais"), 1, "un"));
        let mut watched = Watched::default();
        watched.next_request(1, &snapshot, EVERY).unwrap();
        let there = BranchState {
            exists: true,
            pull_request: None,
        };
        let repository = "https://github.com/exemple/relais";
        watched.receive(repository, Ok([("un".to_owned(), there)].into()));
        watched.receive(repository, Err(Access::Unreachable));
        assert!(watched.state("un").is_some() && watched.to_connect().is_none());
        // La réponse d'un ancien dépôt ne dit rien de celui-ci.
        watched.receive("https://github.com/exemple/autre", Err(Access::NoCli));
        assert_eq!(watched.to_connect(), None);
        watched.receive(repository, Err(Access::SignedOut));
        assert!(watched.state("un").is_none());
        assert_eq!(watched.to_connect(), Some(Access::SignedOut));
    }
}
