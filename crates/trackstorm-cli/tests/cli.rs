//! Les gestes d'une personne au terminal, face à une IA qui écrit dans la même base.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use trackstorm_cli::{Env, Terminal, run};
use trackstorm_core::*;
use trackstorm_store::{Location, Store};

struct Desk {
    dir: tempfile::TempDir,
    env: Env,
}

struct Output {
    code: i32,
    out: String,
    err: String,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("relais.trackstorm");
        Self {
            env: Env {
                locale: Some("fr_FR.UTF-8".into()),
                project: Some(project.to_str().unwrap().into()),
                user: Some("Léa".into()),
                password: None,
            },
            dir,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn try_with(&self, args: &[&str], input: &str) -> Output {
        let args = std::iter::once("trackstorm-cli").chain(args.iter().copied());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            args.map(OsString::from),
            &self.env,
            &mut Terminal {
                input: &mut input.as_bytes(),
                out: &mut out,
                err: &mut err,
            },
        );
        Output {
            code,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.try_with(args, "");
        assert_eq!(output.code, 0, "{args:?} : {}", output.err);
        output.out
    }

    fn fails(&self, code: i32, args: &[&str]) -> String {
        let output = self.try_with(args, "");
        assert_eq!(output.code, code, "{args:?} : {}{}", output.out, output.err);
        output.err
    }

    fn store(&self) -> Store {
        Store::open(&Location::Sqlite(self.path("relais.trackstorm"))).unwrap()
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn contains(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "il manque « {part} » dans :\n{text}");
    }
}

/// Une IA, qui ne passe jamais par la ligne de commande.
fn agent(store: &mut Store, label: &str) -> Actor {
    let new = NewSession {
        label: label.into(),
        client: Some("client-exemple".into()),
        ..Default::default()
    };
    let lea = Actor::Human("Léa".into());
    let done = store.execute(&lea, &Command::RegisterSession(new), None);
    Actor::Agent(done.unwrap().created_session().unwrap())
}

fn act(store: &mut Store, actor: &Actor, command: Command) {
    store.execute(actor, &command, None).unwrap();
}

#[test]
fn smtp_42_is_followed_from_the_terminal() {
    let desk = Desk::new();
    contains(
        &desk.ok(&["new", "Relais SMTP", "--prefix", "smtp"]),
        &["Relais SMTP", "relais.trackstorm"],
    );
    desk.ok(&["add", "Écrire le format de la file"]);
    let created = desk.ok(&[
        "add",
        "Conserver la file après un redémarrage",
        "--criterion",
        "Un message en attente survit à un arrêt brutal",
        "--criterion",
        "Aucun doublon après la reprise",
        "--priority",
        "p1",
    ]);
    contains(&created, &["SMTP-2 créée"]);

    let mut store = desk.store();
    let a = agent(&mut store, "Agent A");
    let task = store.project().task_by_number(2).unwrap().id;
    let claim = |scope: &str| Command::Claim {
        task,
        scope: scope.into(),
        reason: String::new(),
        branch: String::new(),
    };
    act(&mut store, &a, claim("Le stockage"));
    let ask = Command::Ask {
        task,
        text: "Garder les messages combien de temps ?".into(),
        options: vec!["7 jours".into(), "30 jours".into()],
        blocking: true,
    };
    act(&mut store, &a, ask);

    contains(
        &desk.ok(&["status"]),
        &[
            "À toi de jouer",
            "répondre à Q1",
            "Garder les messages combien de temps ?",
            "• 30 jours",
            "[Bloquée]",
            "Agent A (S1), active",
        ],
    );
    let answered = desk.ok(&["answer", "q1", "7 jours"]);
    contains(&answered, &["SMTP-2", "task_claim", "question Q1"]);
    contains(
        &desk.fails(1, &["answer", "Q1", "30 jours"]),
        &["Q1 a déjà été traitée"],
    );

    // L'IA s'arrête ; une autre reprend, puis soumet.
    let note = Command::Note {
        task,
        text: "Le fichier est écrit".into(),
        next_step: "Couper le courant au milieu d'un envoi".into(),
        corrects: None,
        images: vec![],
    };
    act(&mut store, &a, note);
    let Actor::Agent(session) = a else { panic!() };
    store.end_sessions(&[session]).unwrap();
    contains(
        &desk.ok(&["show", "2"]),
        &["Par où continuer : Couper le courant"],
    );
    contains(
        &desk.ok(&["status"]),
        &["[À reprendre]", "Agent A (S1), partie"],
    );
    let b = agent(&mut store, "Agent B");
    act(&mut store, &b, claim("La reprise"));
    let evidence = |criterion, observed: &str| NewEvidence {
        criterion,
        observed: observed.into(),
        limits: "Un seul poste".into(),
        link: String::new(),
    };
    let submit = Command::Submit {
        task,
        summary: "La file survit".into(),
        evidence: vec![
            evidence(1, "100 messages retrouvés"),
            evidence(2, "Aucun doublon sur 100"),
        ],
    };
    act(&mut store, &b, submit.clone());
    contains(&desk.ok(&["status"]), &["valider ou renvoyer"]);
    contains(
        &desk.ok(&["show", "SMTP-2"]),
        &[
            "À valider · P1 · Agent B (S2)",
            "Agent A (S1), responsable : Le stockage",
            "[x] 2. Aucun doublon",
            "déclaré par Agent B (S2)",
            "Limites : Un seul poste",
            "client-exemple, non renseigné",
            "Dernière décision : 7 jours (Léa",
        ],
    );
    let back = ["send-back", "2", "Un doublon hier", "--criterion", "2"];
    contains(&desk.ok(&back), &["SMTP-2 : En cours"]);
    contains(&desk.ok(&["show", "2"]), &["[ ] 2.", "Un doublon hier"]);
    act(&mut store, &b, claim("Le doublon"));
    act(&mut store, &b, submit);
    contains(
        &desk.ok(&["close", "SMTP-2", "Vérifié chez moi"]),
        &["Terminée"],
    );
    let shown = desk.ok(&["show", "SMTP-2", "--history"]);
    contains(
        &shown,
        &["a repris la tâche à Agent A (S1)", "a terminé la tâche"],
    );
    // Il n'y a plus rien à continuer.
    assert!(!desk.ok(&["show", "2"]).contains("Par où continuer : "));

    // Une restauration rend exactement la même fiche.
    let backup = desk.path("copie.trackstorm");
    desk.ok(&["backup", text(&backup)]);
    let elsewhere = desk.path("ailleurs.trackstorm");
    let project = ["--project", text(&elsewhere)];
    desk.ok(&[&project[..], &["restore", text(&backup)]].concat());
    let restored = desk.ok(&[&project[..], &["show", "2", "--history"]].concat());
    assert_eq!(restored, shown);
    assert_eq!(
        desk.ok(&[&project[..], &["log"]].concat()),
        desk.ok(&["log"])
    );
}

#[test]
fn a_person_edits_and_a_refusal_changes_nothing() {
    let desk = Desk::new();
    desk.ok(&["new", "P", "--prefix", "P"]);
    desk.ok(&["add", "Première", "--criterion", "Vue"]);
    contains(
        &desk.ok(&["add", "Premiere", "--requires", "P-1"]),
        &["P-2 créée", "Ressemble à P-1"],
    );
    let edit = ["edit", "P-1", "--due", "2027-02-30"];
    contains(&desk.fails(1, &edit), &["AAAA-MM-JJ"]);
    let edit = ["edit", "P-1", "--requires", "P-2"];
    contains(&desk.fails(1, &edit), &["boucle avec P-"]);
    let edited = desk.ok(&["edit", "P-1", "--title", "Autre", "--tag", "réseau"]);
    contains(&edited, &["Titre : Première → Autre", "réseau"]);
    contains(&desk.ok(&["edit", "P-1", "--title", "Autre"]), &["Rien"]);
    contains(&desk.ok(&["list", "autre"]), &["P-1"]);
    contains(&desk.ok(&["list", "introuvable"]), &["Aucune tâche"]);
    desk.ok(&["assign", "P-1", "Marc"]);
    contains(&desk.ok(&["status", "--as", "Marc"]), &["à faire par toi"]);
    let configured = desk.ok(&["configure", "--validation", "human"]);
    contains(&configured, &["une personne valide tout"]);
    contains(&desk.ok(&["cancel", "P-1", "Inutile"]), &["Annulée"]);
    contains(
        &desk.ok(&["status"]),
        &["remplacer un prérequis annulé", "P-2"],
    );
    contains(&desk.ok(&["reopen", "P-1", "En fait si"]), &["P-1 : "]);
}

#[test]
fn a_person_reads_and_replaces_the_shared_plan() {
    let desk = Desk::new();
    desk.ok(&["new", "P", "--prefix", "P"]);
    contains(&desk.ok(&["plan"]), &["pas encore de plan"]);
    let file = desk.path("plan.md");
    std::fs::write(&file, "# D'abord\n- [ ] La file").unwrap();
    let write = ["plan", "--write", text(&file)];
    contains(&desk.ok(&write), &["Plan enregistré"]);
    contains(&desk.ok(&write), &["Rien à changer"]);
    contains(&desk.ok(&["plan"]), &["# D'abord\n- [ ] La file", "Léa"]);
    let typed = desk.try_with(&["plan", "--write", "-", "--reason", "Fini"], "La suite\n");
    assert_eq!(typed.code, 0, "{}", typed.err);
    contains(&desk.ok(&["plan"]), &["La suite"]);
    // Le journal dit qui et pourquoi, pas le plan entier.
    let log = desk.ok(&["log"]);
    contains(&log, &["a écrit le plan du projet", "Fini"]);
    assert!(!log.contains("La suite"), "{log}");
    let removed = desk.try_with(&["plan", "--write", "-"], "");
    contains(&removed.out, &["Plan retiré"]);
    contains(
        &desk.fails(2, &["plan", "--write", "absent.md"]),
        &["Erreur"],
    );
}

#[test]
fn branches_are_shown_only_with_a_repository() {
    let desk = Desk::new();
    desk.ok(&["new", "P", "--prefix", "P"]);
    desk.ok(&["add", "La file", "--criterion", "Vue"]);
    let edited = desk.ok(&["edit", "P-1", "--branch", "file"]);
    contains(&edited, &["Branche : ∅ → file"]);
    let shown = desk.ok(&["show", "P-1"]);
    let before_events = shown.split("Derniers événements").next().unwrap();
    assert!(!before_events.contains("Branche"), "{shown}");
    let bad = ["configure", "--repository", "C:\\travail"];
    contains(&desk.fails(1, &bad), &["github.com/nom/projet"]);
    let link = [
        "configure",
        "--repository",
        "git@github.com:exemple/relais.git",
    ];
    let github = "Dépôt Git : https://github.com/exemple/relais";
    contains(&desk.ok(&link), &[github]);
    contains(&desk.ok(&["show", "P-1"]), &["Branche : file"]);
    let bad = ["edit", "P-1", "--branch", "a b"];
    contains(&desk.fails(1, &bad), &["sans espace"]);
    let none = desk.ok(&["configure", "--repository", "none"]);
    assert!(!none.contains("Dépôt"), "{none}");
}

#[test]
fn a_secret_is_asked_for_and_removed() {
    let desk = Desk::new();
    desk.ok(&["new", "P", "--prefix", "P"]);
    desk.ok(&["add", "Se connecter", "--description", "Avec hunter2"]);
    let done = desk.try_with(&["redact", "--reason", "Mot de passe"], "hunter2\n");
    assert_eq!(done.code, 0, "{}", done.err);
    contains(&done.out, &["1 endroits", "sauvegardes"]);
    assert!(!desk.ok(&["show", "1"]).contains("hunter2"));
    contains(&desk.ok(&["log"]), &["a retiré un texte", "Mot de passe"]);
    assert_eq!(desk.try_with(&["redact"], "ab\n").code, 2);
    contains(
        &desk.try_with(&["redact"], "hunter2\r\n").out,
        &["nulle part"],
    );
}

#[test]
fn problems_are_explained_with_their_own_exit_code() {
    let mut desk = Desk::new();
    contains(&desk.fails(3, &["status"]), &["pas un projet TrackStorm"]);
    desk.ok(&["new", "P", "--prefix", "P"]);
    let again = ["new", "P", "--prefix", "P"];
    contains(&desk.fails(3, &again), &["déjà un fichier"]);
    contains(&desk.fails(2, &["show", "42"]), &["P-1"]);
    contains(&desk.fails(2, &["show", "AUTRE-1"]), &["préfixe est P"]);
    contains(&desk.fails(2, &["answer", "x", "y"]), &["Q3"]);
    contains(&desk.fails(1, &["answer", "Q9", "y"]), &["Q9"]);
    let help = desk.ok(&["--help"]);
    let commands = help.split("Commands:").nth(1).unwrap();
    let commands = commands.split("Options:").next().unwrap();
    for line in commands.lines().filter(|line| !line.trim().is_empty()) {
        let explained = line.split_whitespace().count() > 1;
        assert!(explained, "sans explication : {line}");
    }
    let english = desk.ok(&["status", "--lang", "en"]);
    contains(&english, &["Your turn", "Nothing is waiting"]);
    desk.env.project = None;
    contains(&desk.fails(2, &["status"]), &["TRACKSTORM_PROJECT"]);
}

#[test]
fn a_person_follows_the_captures_and_writes_to_the_agent() {
    let desk = Desk::new();
    desk.ok(&["new", "P", "--prefix", "P"]);
    desk.ok(&[
        "add",
        "Afficher",
        "--criterion",
        "Vu",
        "--group",
        "L'application",
    ]);
    desk.ok(&["add", "Publier"]);
    let list = desk.ok(&["list"]);
    contains(&list, &["L'application\n  P-1", "Sans groupe\n  P-2"]);
    desk.ok(&["edit", "P-2", "--group", "L'application"]);
    assert!(!desk.ok(&["list"]).contains("Sans groupe"));

    let screen = desk.path("ecran.png");
    let color = image::Rgb([20_u8, 90, 200]);
    let picture = image::RgbImage::from_pixel(640, 360, color);
    picture.save(&screen).unwrap();
    let note = ["note", "P-1", "La liste s'affiche"];
    let with = |more: &[&str]| desk.try_with(&[&note[..], more].concat(), "");
    let lonely = with(&["--image", text(&screen)]);
    assert_eq!(lonely.code, 2);
    contains(&lonely.err, &["légende"]);
    let absent = desk.path("absente.png");
    let missing = with(&["--image", text(&absent), "--caption", "Rien"]);
    assert_eq!(missing.code, 2);
    contains(&missing.err, &["absente.png : aucun fichier"]);
    let sent = with(&["--image", text(&screen), "--caption", "La liste"]);
    assert_eq!(sent.code, 0, "{}", sent.err);
    contains(
        &desk.ok(&["show", "P-1"]),
        &["Capture 1 : La liste", "L'application"],
    );

    // Une capture s'extrait, sans rien écraser.
    let copy = desk.path("copie");
    contains(&desk.ok(&["image", "1", text(&copy)]), &["copie.png"]);
    let copied = image::open(desk.path("copie.png")).unwrap();
    assert_eq!(copied.to_rgb8(), picture);
    contains(&desk.fails(3, &["image", "1", text(&copy)]), &["copie.png"]);
    contains(&desk.fails(1, &["image", "9", text(&copy)]), &["capture 9"]);

    let removed = desk.ok(&["remove-image", "1", "--reason", "Trop visible"]);
    contains(&removed, &["Capture 1 retirée", "sauvegardes"]);
    let shown = desk.ok(&["show", "P-1"]);
    contains(
        &shown,
        &[
            "La liste (retirée)",
            "a retiré la capture 1",
            "Trop visible",
        ],
    );
    desk.fails(1, &["image", "1", text(&copy)]);
    desk.fails(1, &["remove-image", "1"]);

    let mut store = desk.store();
    let a = agent(&mut store, "Agent A");
    desk.ok(&["message", "P-1", "Plus grand, s'il te plaît"]);
    contains(
        &desk.ok(&["show", "P-1"]),
        &["Léa a écrit à l’agent", "Message : Plus grand"],
    );
    desk.ok(&["assign", "P-1", "S1"]);
    contains(
        &desk.fails(1, &["assign", "P-2", "S9"]),
        &["session n’existe pas"],
    );
    contains(
        &desk.ok(&["show", "P-1"]),
        &["À faire · P2 · Agent A (S1), active"],
    );
    let Actor::Agent(session) = a else { panic!() };
    store.end_sessions(&[session]).unwrap();
    contains(
        &desk.fails(1, &["assign", "P-2", "s1"]),
        &["agent est parti"],
    );
}

#[test]
fn the_rights_of_a_member_are_printed_without_opening_a_project() {
    let desk = Desk::new();
    contains(
        &desk.ok(&["grants", "malik"]),
        &["ON project, sessions, tasks", "TO \"malik\";"],
    );
}
