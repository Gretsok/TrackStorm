//! Ce qu'une personne fait dans la fenêtre, jusqu'à ce qui est écrit sur le disque.

mod common;

use common::{App, FakeLauncher, NOW, Options, version};
use egui::{Key, Modifiers, accesskit::Role, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use std::{sync::Arc, time::Duration};
use trackstorm_app::{settings::Settings, versions::VersionSource};
use trackstorm_core::{
    Actor, Author, Command, EventBody, NewEvidence, NewSession, Phase, Priority, Project,
    QuestionOutcome, Seq, Status, Task,
};
use trackstorm_git::Access;
use trackstorm_sound::Cue;
use trackstorm_store::{Location, Store};

fn task<'a>(project: &'a Project, title: &str) -> &'a Task {
    let mut tasks = project.all_tasks();
    tasks
        .find(|t| t.title == title)
        .unwrap_or_else(|| panic!("pas de tâche « {title} »"))
}

fn phase(app: &App, title: &str) -> Phase {
    let project = app.stored();
    project.phase(task(&project, title), NOW)
}

/// Le texte parti vers le presse-papiers.
fn copied(app: &mut App, name: &str) -> String {
    app.node(name).click();
    for _ in 0..4 {
        app.harness.step();
        let commands = &app.harness.output().platform_output.commands;
        let text = commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        if let Some(text) = text {
            app.settle();
            return text;
        }
    }
    panic!("rien n'a été copié");
}

#[test]
fn an_answer_goes_straight_to_the_agent() {
    let mut app = App::new(Options::default());
    app.click("Ce qui t’attend : 3");
    app.take_cues();
    app.click("Le plus simple");
    let project = app.stored();
    let question = &task(&project, "Panier et paiement").questions[0];
    let Some(QuestionOutcome::Answered(answer)) = &question.outcome else {
        panic!("sans réponse : {:?}", question.outcome);
    };
    assert_eq!(answer.text, "Le plus simple");
    assert_eq!(answer.by, Author::Human("Ana".into()));
    assert_eq!(app.take_cues(), [Cue::Send]);
    assert!(app.has("2 tâches t’attendent"));
}

#[test]
fn another_answer_is_written_by_hand() {
    let mut app = App::new(Options::default());
    app.click("Panier et paiement");
    app.click("Autre réponse");
    app.write("Ta réponse", "Le second, le contrat est signé.");
    app.press(Key::Enter);
    let EventBody::Decision { text, .. } = app.last_event().body else {
        panic!("{:?}", app.last_event());
    };
    assert_eq!(text, "Le second, le contrat est signé.");
    assert!(!app.has("Autre réponse"));
}

#[test]
fn a_person_approves_or_sends_back() {
    let mut app = App::new(Options::default());
    app.click("Refaire la page d’accueil");
    app.take_cues();
    app.click("Valider");
    assert_eq!(phase(&app, "Refaire la page d’accueil"), Phase::Done);
    assert_eq!(app.take_cues(), [Cue::Approve]);

    let mut app = App::new(Options::default());
    app.click("Refaire la page d’accueil");
    app.click("Il manque quelque chose");
    app.press(Key::Enter);
    assert_eq!(
        phase(&app, "Refaire la page d’accueil"),
        Phase::Review,
        "un motif est demandé"
    );
    app.write("Qu’est-ce qui manque ?", "Le bouton est trop bas.");
    app.click("Envoyer");
    assert_eq!(phase(&app, "Refaire la page d’accueil"), Phase::InProgress);
}

#[test]
fn a_stopped_agent_is_relayed_with_a_ready_text() {
    let mut app = App::new(Options::default());
    app.click("Photos des pains");
    app.click("Relancer un agent");
    let text = copied(&mut app, "Copier");
    assert!(
        text.contains("PAIN-4") && text.contains("task_claim"),
        "{text}"
    );
}

#[test]
fn a_task_is_written_from_the_sheet() {
    let mut app = App::new(Options::default());
    app.take_cues();
    app.write("Ajouter une tâche dans Contenu", "Traduire les menus");
    app.press(Key::Enter);
    let project = app.stored();
    let new = task(&project, "Traduire les menus");
    assert_eq!(project.group_of(new), "Contenu");
    assert_eq!(app.take_cues(), [Cue::Create]);
    // Le champ reste prêt pour la suivante.
    assert!(app.node("Ajouter une tâche dans Contenu").is_focused());

    app.click("Nouvelle tâche");
    app.harness
        .event(egui::Event::Text("Imprimer les affiches".into()));
    app.settle();
    app.press(Key::Enter);
    task(&app.stored(), "Imprimer les affiches");
}

#[test]
fn cells_change_what_they_show() {
    let mut app = App::new(Options {
        size: [1600.0, 820.0],
        ..Options::default()
    });
    app.click("Priorité de « Photos des pains » : Normale");
    app.click("Urgente");
    app.click("Échéance de « Photos des pains » : Hier");
    app.click("Demain");
    app.click("Agent de « Choisir l’adresse du site » : Personne");
    app.click("Moi");
    app.click("Échéance de « Écrire l’histoire de la maison » : ");
    app.click("Mois suivant");
    app.click("15 janv. 2027");
    let project = app.stored();
    let photos = task(&project, "Photos des pains");
    assert_eq!(photos.priority, Priority::P0);
    assert_eq!(photos.due.as_deref(), Some("2026-12-29"));
    let address = task(&project, "Choisir l’adresse du site");
    assert_eq!(address.owner().unwrap().who, Author::Human("Ana".into()));
    assert_eq!(address.status, Status::Todo, "confier n'est pas commencer");
    let story = task(&project, "Écrire l’histoire de la maison");
    assert_eq!(story.due.as_deref(), Some("2027-01-15"));
}

#[test]
fn several_tasks_change_together() {
    let mut app = App::new(Options::default());
    app.click("Choisir « Photos des pains »");
    app.node("Choisir « Choisir l’adresse du site »")
        .click_modifiers(Modifiers::SHIFT);
    app.settle();
    assert!(app.has("4 tâches choisies"), "{}", app.names());
    app.click("Priorité");
    app.click("Basse");
    let project = app.stored();
    let priority = |title| task(&project, title).priority;
    assert_eq!(priority("Photos des pains"), Priority::P3);
    // Terminée, celle-ci ne change plus : c'est dit, et les suivantes changent quand même.
    assert_eq!(priority("Horaires des fêtes"), Priority::P1);
    assert_eq!(priority("Choisir l’adresse du site"), Priority::P3);
    assert!(
        app.has("la tâche est au statut « Terminée »"),
        "{}",
        app.names()
    );
    app.press(Key::Escape);
    assert!(!app.has("tâches choisies"));
}

#[test]
fn a_task_is_renamed_in_place() {
    let mut app = App::new(Options::default());
    app.node("Photos des pains").focus();
    app.settle();
    app.press(Key::F2);
    app.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    app.harness
        .event(egui::Event::Text("Photos des brioches".into()));
    app.settle();
    app.press(Key::Enter);
    task(&app.stored(), "Photos des brioches");
}

#[test]
fn filters_narrow_the_sheet_and_stay_for_next_time() {
    let mut app = App::new(Options::default());
    app.click("Filtrer");
    app.click("Arrêté");
    app.press(Key::Escape);
    assert!(app.has("Choisir « Photos des pains »"));
    assert!(!app.has("Choisir « Panier et paiement »"));
    let saved = Settings::load(&app.dir.path().join("settings.toml"));
    assert_eq!(saved.projects[0].view.filter.phases.len(), 1);
    app.click("Retirer le filtre Arrêté");
    assert!(app.has("Choisir « Panier et paiement »"));

    app.write("Rechercher une tâche", "histoire");
    assert!(app.has("Choisir « Écrire l’histoire de la maison »"));
    assert!(!app.has("Choisir « Panier et paiement »"));
    app.write("Rechercher une tâche", "zzz");
    assert!(app.has("Aucune tâche trouvée."));
    app.click("Effacer la recherche");
    assert!(app.has("Choisir « Panier et paiement »"));
}

#[test]
fn what_agents_do_is_seen_and_heard() {
    let mut app = App::new(Options::default());
    app.take_cues();
    let project = app.stored();
    let order = task(&project, "Prendre commande pour le lendemain").id;
    let note = Command::Note {
        task: order,
        text: "Les commandes ferment à 20 h.".into(),
        next_step: String::new(),
        corrects: None,
        images: vec![],
    };
    app.agent("Vitrine", &note);
    app.until("la nouvelle", |app| {
        app.has("Les commandes ferment à 20 h.")
    });
    app.settle();
    assert_eq!(app.take_cues(), [Cue::News]);

    let ask = Command::Ask {
        task: order,
        text: "On livre aussi ?".into(),
        options: vec!["Oui".into(), "Non".into()],
        blocking: true,
    };
    app.agent("Vitrine", &ask);
    app.until("la question", |app| app.has("Ce qui t’attend : 4"));
    app.settle();
    assert_eq!(app.take_cues(), [Cue::Call]);
}

/// Celui qui aide sur la tâche d'un autre travaille aussi : la barre de gauche dit sur quoi.
#[test]
fn an_agent_that_helps_is_not_idle() {
    let mut app = App::new(Options::default());
    let cart = task(&app.stored(), "Panier et paiement").id;
    let arrival = Command::RegisterSession(NewSession {
        label: "Relecture".into(),
        ..NewSession::default()
    });
    let ana = Actor::Human("Ana".into());
    app.store().execute(&ana, &arrival, None).unwrap();
    app.until("l'arrivée", |app| app.has("Relecture : Sans tâche"));
    let join = Command::Join {
        task: cart,
        scope: "Relire le code".into(),
    };
    app.agent("Relecture", &join);
    app.until("sa tâche", |app| app.has("Relecture : Panier et paiement"));
}

#[test]
fn the_activity_says_what_happened_since_the_last_visit() {
    let mut app = App::new(Options::default());
    app.click("Vues du projet : Activité");
    let mark = "Ta dernière visite";
    assert!(!app.has(mark), "première visite : tout est nouveau");
    app.click("Ce qui t’attend : 3");
    app.click("Site de la boulangerie");
    assert!(!app.has(mark), "rien n'est arrivé");

    app.click("Ce qui t’attend : 3");
    let id = task(&app.stored(), "Prendre commande pour le lendemain").id;
    let note = Command::Note {
        task: id,
        text: "Les heures de retrait sont affichées.".into(),
        next_step: String::new(),
        corrects: None,
        images: Vec::new(),
    };
    app.agent("Vitrine", &note);
    app.click("Site de la boulangerie");
    app.until("le compte rendu", |app| {
        app.has("Les heures de retrait sont affichées.")
    });
    assert!(app.has(mark));

    // La fermeture termine la visite : au prochain lancement, tout est vu.
    eframe::App::on_exit(app.harness.state_mut());
    let saved = Settings::load(&app.dir.path().join("settings.toml"));
    assert_eq!(saved.projects[0].view.visited, app.last_event().seq);
}

#[test]
fn a_person_writes_to_the_agent() {
    let mut app = App::new(Options::default());
    app.click("Prendre commande pour le lendemain");
    app.reach("Écrire à Vitrine");
    app.write("Écrire à Vitrine", "Pense aux jours fériés.");
    app.press(Key::Enter);
    let EventBody::Message { text } = app.last_event().body else {
        panic!("{:?}", app.last_event());
    };
    assert_eq!(text, "Pense aux jours fériés.");
    assert!(
        app.has("Pense aux jours fériés."),
        "elle apparaît dans le déroulé"
    );
}

#[test]
fn a_change_made_twice_is_refused_out_loud() {
    // La réponse de Marc n'est pas encore à l'écran quand on clique.
    let mut app = App::new(Options {
        look_every: Duration::from_secs(3_600),
        ..Options::default()
    });
    app.click("Ce qui t’attend : 3");
    app.take_cues();
    marc(&app, &answer_from_marc());
    app.node("Le plus simple").click();
    app.harness.step();
    app.until("le refus", |app| app.has("a déjà été traitée"));
    assert!(app.take_cues().contains(&Cue::Refuse));
}

/// Quelqu'un d'autre agit, sur la même base.
fn marc(app: &App, command: &Command) {
    let marc = Actor::Human("Marc".into());
    app.store().execute(&marc, command, None).unwrap();
}

fn answer_from_marc() -> Command {
    Command::Answer {
        question: 1,
        text: "Celui de ma banque".into(),
    }
}

/// La liste remonte quand Marc répond : le clic déjà parti tombe sur « Valider » d'une autre tâche.
#[test]
fn a_click_on_a_list_that_just_moved_decides_nothing() {
    let mut app = App::new(Options::default());
    app.click("Ce qui t’attend : 3");
    let aim = app.node("Le plus simple").rect().center();
    marc(&app, &answer_from_marc());
    app.until("la réponse de Marc", |app| !app.has("Le plus simple"));
    assert!(app.node("Valider").rect().contains(aim));
    app.click_at(aim);
    let title = "Refaire la page d’accueil";
    assert_eq!(
        phase(&app, title),
        Phase::Review,
        "personne n'a rien validé"
    );
    // Le temps de voir ce qui est là, le même clic est voulu.
    app.pass(1.0);
    app.click_at(aim);
    assert_eq!(phase(&app, title), Phase::Done);
}

/// Au clavier : le bouton choisi disparaît, le suivant ne prend pas sa place sous la touche Entrée.
#[test]
fn a_button_that_leaves_does_not_hand_its_focus_to_the_next_task() {
    let mut app = App::new(Options::default());
    let title = "Prendre commande pour le lendemain";
    let order = task(&app.stored(), title).id;
    let submit = Command::Submit {
        task: order,
        summary: "C’est prêt.".into(),
        evidence: vec![NewEvidence {
            criterion: 1,
            observed: "Commandé pour demain.".into(),
            limits: String::new(),
            link: String::new(),
        }],
    };
    app.agent("Vitrine", &submit);
    app.until("la tâche", |app| app.has("Ce qui t’attend : 4"));
    app.click("Ce qui t’attend : 4");
    let approve = |app: &App| app.harness.get_all_by_label("Valider").count();
    assert_eq!(approve(&app), 2);
    app.harness
        .get_all_by_label("Valider")
        .next()
        .unwrap()
        .focus();
    app.settle();
    let project = app.stored();
    let both = [title, "Refaire la page d’accueil"].map(|t| task(&project, t).id);
    let shown = app
        .harness
        .get_by_role_and_label(Role::Button, title)
        .rect();
    let other = app
        .harness
        .get_by_role_and_label(Role::Button, "Refaire la page d’accueil");
    let (first, second) = if shown.top() < other.rect().top() {
        (both[0], both[1])
    } else {
        (both[1], both[0])
    };
    let close = Command::Close {
        task: first,
        comment: String::new(),
    };
    marc(&app, &close);
    app.until("la validation de Marc", |app| approve(app) == 1);
    app.pass(1.0);
    app.press(Key::Enter);
    let status = app.stored().task(second).unwrap().status;
    assert_eq!(status, Status::InReview, "personne ne l'a validée");
}

#[test]
fn settings_apply_at_once() {
    let mut app = App::new(Options::default());
    app.click("Réglages");
    app.click("Langue : DE");
    assert!(app.has("Wartet auf dich"));
    app.click("Design: Dunkel");
    assert!(app.ctx().global_style().visuals.dark_mode);
    app.click("Töne: Keine");
    app.take_cues();
    app.press(Key::Escape);
    app.click(
        "Bread"
            .to_owned()
            .as_str()
            .replace("Bread", "Photos des pains")
            .as_str(),
    );
    assert!(app.take_cues().is_empty(), "plus aucun son");
    let saved = Settings::load(&app.dir.path().join("settings.toml"));
    assert_eq!(saved.lang, Some(trackstorm_i18n::Lang::De));
}

#[test]
fn a_first_project_is_born_from_the_home_page() {
    let mut app = App::new(Options {
        demo: false,
        ..Options::default()
    });
    let path = app.dir.path().join("Fournil.trackstorm");
    *app.files.0.lock().unwrap() = Some(path.clone());
    app.write("Nom du projet", "Le fournil");
    app.click("Créer le projet");
    app.until("le projet", |app| app.has("Aucune tâche pour l’instant."));
    let store = app.store_at(&path);
    assert_eq!(store.project().name, "Le fournil");
    assert_eq!(store.project().prefix, "LF");
    app.click("Écrire la première tâche");
    app.harness
        .event(egui::Event::Text("Allumer le four".into()));
    app.settle();
    app.press(Key::Enter);
    task(app.store_at(&path).project(), "Allumer le four");
}

#[test]
fn a_project_in_a_synchronised_folder_gets_a_lasting_warning() {
    let mut app = App::new(Options {
        demo: false,
        ..Options::default()
    });
    let folder = app.dir.path().join("OneDrive");
    std::fs::create_dir(&folder).unwrap();
    *app.files.0.lock().unwrap() = Some(folder.join("Fournil.trackstorm"));
    app.write("Nom du projet", "Le fournil");
    app.click("Créer le projet");
    app.until("le projet", |app| app.has("Aucune tâche pour l’instant."));
    let warning = trackstorm_i18n::Lang::Fr.tr_with("app.synchronised", &[("service", "OneDrive")]);
    assert!(app.has(&warning), "{}", app.names());
    // Un risque pour les données ne s'efface pas tout seul.
    app.harness.input_mut().time = Some(60.0);
    app.settle();
    assert!(app.has(&warning));
    app.click("Fermer le message");
    assert!(!app.has(&warning));
}

#[test]
fn a_copy_of_an_open_project_is_not_opened_beside_it() {
    let mut app = App::new(Options::default());
    let copy = app.dir.path().join("Copie.trackstorm");
    Store::backup(&Location::Sqlite(app.path()), &copy).unwrap();
    *app.files.0.lock().unwrap() = Some(copy);
    app.click("Ajouter un projet");
    app.click("Ouvrir un projet");
    // Deux copies s'écarteraient l'une de l'autre sans que personne le voie.
    app.until("l'explication", |app| app.has("est déjà ouvert"));
    app.harness.step();
    let menu = app.harness.query_all_by_label("Site de la boulangerie");
    assert_eq!(menu.count(), 1, "{}", app.names());
    assert!(app.has("Prendre commande pour le lendemain"), "l'original");
}

#[test]
fn a_project_that_cannot_open_says_why() {
    let mut app = App::new(Options {
        demo: false,
        ..Options::default()
    });
    let photo = app.dir.path().join("photo.trackstorm");
    std::fs::write(&photo, b"pas un projet").unwrap();
    *app.files.0.lock().unwrap() = Some(photo.clone());
    app.click("Ouvrir un projet");
    app.until("l'explication", |app| {
        app.has("n’est pas un projet TrackStorm")
    });
    app.click("Retirer du menu");
    assert!(app.has("Rien n’a été effacé."));
    assert_eq!(std::fs::read(photo).unwrap(), b"pas un projet");
}

#[test]
fn an_older_project_is_updated_after_a_copy() {
    let mut app = App::new(Options {
        demo: false,
        ..Options::default()
    });
    let old = app.dir.path().join("Ancien.trackstorm");
    let data = "../trackstorm-store/tests/data/format-1.trackstorm";
    std::fs::copy(data, &old).unwrap();
    *app.files.0.lock().unwrap() = Some(old.clone());
    app.click("Ouvrir un projet");
    app.until("la proposition", |app| app.has("Mettre à jour le projet"));
    app.click("Mettre à jour le projet");
    app.until("la feuille", |app| app.has("Vues du projet : Tableau"));
    let copy = app.dir.path().join("Ancien (avant mise à jour).trackstorm");
    assert_eq!(
        std::fs::read(copy).unwrap().len(),
        std::fs::read(data).unwrap().len()
    );
}

#[test]
fn a_project_is_renamed_from_the_keyboard() {
    let mut app = App::new(Options::default());
    app.node("Site de la boulangerie").focus();
    app.settle();
    app.click("Options de Site de la boulangerie");
    app.click("Renommer");
    assert!(app.node("Nom du projet").is_focused(), "prêt à écrire");
    app.write("Nom du projet", " du coin");
    app.press(egui::Key::Enter);
    app.until("le nouveau nom", |app| {
        app.stored().name == "Site de la boulangerie du coin"
    });
}

#[test]
fn a_project_is_told_how_to_meet_an_agent() {
    let mut app = App::new(Options::default());
    app.node("Site de la boulangerie").focus();
    app.settle();
    app.click("Options de Site de la boulangerie");
    app.click("Connecter une IA");
    assert!(app.has("claude mcp add trackstorm -- \"trackstorm-mcp\""));
    app.press(Key::Escape);
    assert!(!app.has("claude mcp add"));
}

#[test]
fn the_kanban_and_the_keyboard_open_a_task() {
    let mut app = App::new(Options::default());
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    app.settle();
    assert!(app.has("Attend quelqu’un : 3"));
    let card = "Photos des pains";
    let mut nodes = app.harness.query_all_by(|n| {
        n.role() == Role::Button && n.label().is_some_and(|l| l.starts_with(card))
    });
    nodes.next().unwrap().click();
    drop(nodes);
    app.settle();
    assert!(app.has("Fermer la tâche"));
    app.press(Key::Escape);
    assert!(!app.has("Fermer la tâche"));
}

#[test]
fn a_card_is_dropped_only_where_a_gesture_leads() {
    let mut app = App::new(Options::default());
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    app.settle();
    let lane =
        |app: &App, name: &str| app.harness.get_by_label(name).rect().center() + vec2(0.0, 420.0);
    let card = |app: &App, title: &str| {
        let mut nodes = app
            .harness
            .query_all_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l == title));
        // Le titre se lit aussi dans le menu, chez l'agent qui y travaille.
        nodes.next_back().unwrap().rect().center()
    };

    // Approuvée d'un geste.
    let (from, to) = (
        card(&app, "Refaire la page d’accueil"),
        lane(&app, "Terminé : 1"),
    );
    app.carry(from, to);
    app.harness.drop_at(to);
    app.settle();
    app.until("la validation", |app| {
        task(&app.stored(), "Refaire la page d’accueil").status == Status::Done
    });

    // Plusieurs gestes mènent à « En cours » : on demande lequel.
    let (from, to) = (
        card(&app, "Choisir l’adresse du site"),
        lane(&app, "En cours : 1"),
    );
    app.carry(from, to);
    app.harness.drop_at(to);
    app.settle();
    assert!(app.has("Je m’en occupe") && !app.has("C’est déjà fait"));
    app.click("Je m’en occupe");
    app.until("la prise", |app| {
        task(&app.stored(), "Choisir l’adresse du site").status == Status::InProgress
    });

    // Une tâche terminée ne se remet pas en cours, et Échap renonce.
    let before = app.stored();
    let (from, to) = (card(&app, "Horaires des fêtes"), lane(&app, "En cours : 2"));
    app.carry(from, to);
    app.harness.drop_at(to);
    app.settle();
    let (from, to) = (card(&app, "Photos des pains"), lane(&app, "Terminé : 2"));
    app.carry(from, to);
    app.press(Key::Escape);
    app.harness.drop_at(to);
    app.settle();
    assert!(!app.has("Fermer la tâche"));
    assert_eq!(app.stored(), before);

    // Changer de vue en la tenant y renonce aussi : au retour, elle ne tombe pas sous la souris.
    app.carry(from, to);
    let press = |app: &mut App, key| {
        app.harness.key_press_modifiers(Modifiers::COMMAND, key);
        app.settle();
    };
    press(&mut app, Key::Num1);
    app.harness.drop_at(to);
    app.settle();
    press(&mut app, Key::Num2);
    app.settle();
    assert!(!app.has("Fermer la tâche"));
    assert_eq!(app.stored(), before);
}

#[test]
fn arrows_walk_through_the_cells() {
    let mut app = App::new(Options::default());
    app.node("Photos des pains").focus();
    app.settle();
    app.press(Key::ArrowDown);
    assert!(app.node("Écrire l’histoire de la maison").is_focused());
    app.press(Key::ArrowRight);
    assert!(
        app.node("État de « Écrire l’histoire de la maison » : À faire")
            .is_focused()
    );
    app.press(Key::Enter);
    assert!(app.has("Je m’en occupe"));
    app.press(Key::Escape);
    assert!(!app.has("Je m’en occupe"));
}

fn after_a_crash() -> Options {
    Options {
        crash: Some(trackstorm_app::journal::Crash {
            journal: "/journaux/trackstorm-1.txt".into(),
            version: "0.1.0".into(),
            place: "crates/trackstorm-app/src/sheet.rs:12:9".into(),
        }),
        ..Options::default()
    }
}

#[test]
fn a_crash_is_told_at_the_next_start_and_can_be_reported() {
    let mut app = App::new(after_a_crash());
    assert!(app.has("C’était la version 0.1.0."));
    app.click("Voir le journal");
    let report = app.opened_by_a_click_on("Signaler");
    assert!(report[0].contains("sheet.rs:12:9"), "{report:?}");
    app.click("Continuer");
    assert!(!app.has("a planté"));
    app.click("Réglages");
    app.reach("Journaux de l’application");
    app.click("Journaux de l’application");
    let journals = app.dir.path().join("journaux");
    let opened = app.files.1.lock().unwrap().clone();
    assert_eq!(opened, ["/journaux/trackstorm-1.txt".into(), journals]);
}

#[test]
fn enter_or_escape_is_enough_to_go_on_after_a_crash() {
    for key in [Key::Enter, Key::Escape] {
        let mut app = App::new(after_a_crash());
        app.press(key);
        assert!(!app.has("a planté"), "{key:?}");
    }
}

/// Sans le fil des projets, un geste se perdrait sans que personne le voie.
#[test]
fn nothing_is_lost_in_silence_once_the_projects_thread_is_gone() {
    let mut app = App::new(Options::default());
    app.harness.state_mut().stop_projects();
    app.settle();
    let warning = "n’enregistre plus rien";
    assert!(app.has(warning));
    app.click("Fermer le message");
    assert!(!app.has(warning), "dit une seule fois");
    let before = app.last_event().seq;
    app.click("Prendre commande pour le lendemain");
    app.reach("Écrire à Vitrine");
    app.write("Écrire à Vitrine", "Tu me lis ?");
    app.press(Key::Enter);
    assert!(app.has(warning), "un geste perdu se dit");
    assert_eq!(app.last_event().seq, before);
    assert!(app.has("Tu me lis ?"), "le texte n'est pas perdu");
}

/// Rien ne bouge : rien ne doit être redessiné, la batterie d'un portable en dépend.
#[test]
fn a_still_window_asks_for_nothing() {
    let mut app = App::new(Options {
        settings: Settings::default(),
        ..Options::default()
    });
    app.click("Prendre commande pour le lendemain");
    app.harness.run();
    app.settle();
    let delay = app.harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(delay.as_secs() >= 5, "redessine dans {delay:?}");
}

#[track_caller]
fn names_are_unique(app: &App) {
    let mut seen = std::collections::BTreeMap::new();
    for node in app.harness.query_all_by(|n| {
        matches!(
            n.role(),
            Role::Button | Role::CheckBox | Role::RadioButton | Role::TextInput | Role::Slider
        )
    }) {
        let node = node.accesskit_node();
        let name = node.label().unwrap_or_default();
        assert!(
            !name.trim().is_empty(),
            "sans nom : {:?} {:?}",
            node.role(),
            node.bounding_box()
        );
        *seen
            .entry((format!("{:?}", node.role()), name))
            .or_insert(0) += 1;
    }
    let twice: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
    assert!(twice.is_empty(), "noms en double : {twice:?}");
}

/// Un lecteur d'écran ne trouve ni bouton muet, ni deux boutons au même nom.
#[test]
fn every_control_has_its_own_name() {
    for open in ["Panier et paiement", "Refaire la page d’accueil"] {
        let mut app = App::new(Options::default());
        app.click(open);
        names_are_unique(&app);
    }
}

// --- Le plan partagé ---

const PLAN: &str = "Vues du projet : Plan";

fn write_plan(text: &str, expected: Option<Seq>) -> Command {
    Command::WritePlan {
        text: text.into(),
        expected,
        reason: "Ana l’a demandé".into(),
    }
}

fn plan_seq(app: &App) -> Option<Seq> {
    app.stored().plan.map(|p| p.seq)
}

#[test]
fn a_plan_is_written_asked_for_and_changed() {
    let mut app = App::new(Options::default());
    let ana = Actor::Human("Ana".into());
    let removed = write_plan("", plan_seq(&app));
    app.store().execute(&ana, &removed, None).unwrap();
    app.click(PLAN);
    app.until("le plan retiré", |app| app.has("Pas encore de plan."));
    let asked = copied(&mut app, "Le demander à une IA");
    assert!(asked.contains("Site de la boulangerie") && asked.contains("plan_write"));

    app.click("Écrire le plan");
    assert!(app.node("Plan").is_focused(), "prêt à écrire");
    app.write("Plan", "# Ouvrir le 8 janvier");
    app.take_cues();
    app.click("Enregistrer");
    app.until("le plan écrit", |app| app.has("Modifier"));
    let plan = app.stored().plan.unwrap();
    assert_eq!(plan.text, "# Ouvrir le 8 janvier");
    assert_eq!(plan.by, Author::Human("Ana".into()));
    assert!(app.has("Ouvrir le 8 janvier") && !app.has("# Ouvrir"));

    let asked = copied(&mut app, "Copier pour une IA");
    assert!(asked.contains("plan_read"), "{asked}");
    // Du clavier jusqu'au disque, sans la souris.
    app.click("Modifier");
    app.write("Plan", ", sans livraison");
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    app.settle();
    let text = app.stored().plan.unwrap().text;
    assert_eq!(text, "# Ouvrir le 8 janvier, sans livraison");
}

/// Une IA réécrit le plan pendant qu'on le modifie : rien ne s'efface sans qu'on le sache.
#[test]
fn a_plan_rewritten_meanwhile_is_not_lost() {
    let mut app = App::new(Options::default());
    app.click(PLAN);
    app.click("Modifier");
    app.write("Plan", " Et le lundi ?");
    app.agent("Vitrine", &write_plan("Le plan de Vitrine", plan_seq(&app)));
    app.until("la nouvelle", |app| {
        app.has("Vitrine a réécrit le plan pendant que tu écrivais.")
    });
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    app.settle();
    assert_eq!(app.stored().plan.unwrap().text, "Le plan de Vitrine");

    app.pass(1.0);
    app.click("Enregistrer quand même");
    app.until("mon texte", |app| {
        app.stored().plan.unwrap().text.ends_with("Et le lundi ?")
    });
    app.settle();
    let kept = "Voir la version de Vitrine, Aujourd’hui, 22:4";
    assert!(app.has(kept), "{}", app.names());
}

#[test]
fn an_older_plan_is_read_then_taken_back() {
    let mut app = App::new(Options::default());
    let now = app.stored().plan.unwrap().text;
    app.click(PLAN);
    app.click("Voir la version de Ana, Hier, 20:44");
    assert!(!app.has("Qui répond aux messages le dimanche"));
    app.click("Revenir au plan actuel");
    assert!(app.has("Qui répond aux messages le dimanche"));
    assert_eq!(
        app.stored().plan.unwrap().text,
        now,
        "relire ne change rien"
    );

    app.click("Voir la version de Ana, Hier, 20:44");
    app.pass(1.0);
    app.click("Reprendre cette version");
    app.until("la version reprise", |app| {
        let text = app.stored().plan.unwrap().text;
        text.len() < now.len() && now.starts_with(&text)
    });
    let EventBody::PlanWritten { reason, .. } = app.last_event().body else {
        panic!("{:?}", app.last_event());
    };
    assert!(!reason.contains("Hier"), "un jour précis : {reason}");
}

/// Changer d'écran en pleine écriture ne perd rien.
#[test]
fn a_plan_being_written_waits_for_its_author() {
    let mut app = App::new(Options::default());
    app.click(PLAN);
    app.click("Modifier");
    app.write("Plan", " À suivre.");
    app.click("Vues du projet : Tableau");
    app.click("Ce qui t’attend : 3");
    app.click("Site de la boulangerie");
    app.click(PLAN);
    assert!(app.has("À suivre."));
    app.click("Retour");
    assert!(!app.has("À suivre.") && app.has("Modifier"));
}

// --- Le dépôt et les branches ---

const HOME: &str = "Refaire la page d’accueil";

fn with_git(access: Result<(), Access>) -> Options {
    Options {
        git: Some(access),
        ..Options::default()
    }
}

fn project_menu(app: &mut App) {
    app.node("Site de la boulangerie").focus();
    app.settle();
    app.click("Options de Site de la boulangerie");
}

/// Sans dépôt, l'application ne parle ni de branches ni de GitHub.
#[test]
fn without_a_repository_nothing_mentions_branches() {
    let mut app = App::new(Options::default());
    let silent = |app: &App| {
        for word in ["Branche", "branche", "GitHub"] {
            assert!(!app.has(word), "« {word} » :\n{}", app.names());
        }
    };
    silent(&app);
    app.click("Colonnes");
    silent(&app);
    app.press(Key::Escape);
    app.click("Vues du projet : Kanban");
    silent(&app);
    app.click("Vues du projet : Tableau");
    app.click(HOME);
    silent(&app);
    assert!(app.github.asked.lock().unwrap().is_empty());
}

#[test]
fn a_repository_is_found_corrected_and_forgotten() {
    let mut app = App::new(Options::default());
    let found = "https://github.com/exemple/boulangerie";
    *app.github.folder.lock().unwrap() = Some(found.into());
    project_menu(&mut app);
    app.click("Dépôt Git");
    app.until("le dépôt trouvé", |app| {
        app.has("Trouvé dans le dossier")
    });
    app.write("Dépôt Git", " non");
    assert!(
        app.has("Ce n’est pas l’adresse d’un dépôt."),
        "{}",
        app.names()
    );
    app.click("Enregistrer");
    assert_eq!(app.stored().repository(), None, "refusée sans fermer");
    app.node("Dépôt Git").focus();
    app.press(Key::End);
    for _ in 0..4 {
        app.press(Key::Backspace);
    }
    app.click("Enregistrer");
    app.until("le dépôt", |app| app.stored().repository() == Some(found));
    app.until("la colonne", |app| app.has("Branche"));

    project_menu(&mut app);
    app.click("Dépôt Git");
    app.click("Ne plus suivre de dépôt");
    app.until("plus de dépôt", |app| app.stored().repository().is_none());
    app.until("plus de colonne", |app| !app.has("Branche"));
}

#[test]
fn a_branch_is_named_copied_and_opened() {
    let mut app = App::new(with_git(Ok(())));
    app.click(HOME);
    let row = "Branche : pain-1-refaire-la-page-d-accueil, Demande n° 12, ouverte";
    app.click(row);
    assert_eq!(
        copied(&mut app, "Copier le nom"),
        "pain-1-refaire-la-page-d-accueil"
    );
    let pages = [
        ("Voir sur GitHub", "tree/pain-1-refaire-la-page-d-accueil"),
        ("Demande n° 12, ouverte", "pull/12"),
    ];
    for (button, page) in pages {
        app.click(row);
        let opened = app.opened_by_a_click_on(button);
        assert_eq!(
            opened,
            [format!("https://github.com/exemple/boulangerie/{page}")]
        );
        app.settle();
    }

    // Une autre branche, puis un nom que Git refuserait.
    let branch = |app: &App| task(&app.stored(), HOME).branch.clone();
    app.click(row);
    app.write("Nom de la branche", "accueil");
    app.press(Key::Enter);
    app.until("la branche", |app| branch(app) == "accueil");
    app.until("la question", |app| {
        app.github
            .asked
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .iter()
            .any(|n| n == "accueil")
    });
    app.settle();
    app.click("Branche : accueil, Pas sur GitHub");
    assert!(!app.has("Voir sur GitHub"), "elle n'y est pas");
    app.take_cues();
    app.write("Nom de la branche", "deux mots");
    app.press(Key::Enter);
    assert_eq!(branch(&app), "accueil");
    assert_eq!(app.take_cues(), [Cue::Refuse]);
}

#[test]
fn a_task_without_a_branch_is_offered_one() {
    let mut app = App::new(with_git(Ok(())));
    let title = "Écrire l’histoire de la maison";
    app.click(title);
    app.click("Branche : Aucune");
    app.click("pain-5-ecrire-l-histoire-de-la-maison");
    app.until("la branche", |app| {
        task(&app.stored(), title).branch == "pain-5-ecrire-l-histoire-de-la-maison"
    });
    app.settle();
    app.click("Branche : pain-5-ecrire-l-histoire-de-la-maison, Pas sur GitHub");
    app.click("Détacher la branche");
    app.until("plus de branche", |app| {
        task(&app.stored(), title).branch.is_empty()
    });
}

/// L'icône mène à la marche à suivre ; une fois ce poste connecté, elle disparaît.
#[test]
fn github_is_connected_from_this_computer() {
    let mut app = App::new(with_git(Err(Access::NoCli)));
    let before = app.last_event().seq;
    let icon = "Connecter GitHub pour suivre la branche de « Refaire la page d’accueil »";
    app.click(icon);
    assert_eq!(copied(&mut app, "Copier"), "gh auth login");
    let opened = app.opened_by_a_click_on("Ouvrir la page");
    assert_eq!(opened, ["https://cli.github.com"]);
    app.click("Vérifier");
    assert!(app.has("Pas encore connecté."));

    *app.github.access.lock().unwrap() = Err(Access::SignedOut);
    app.click("Vérifier");
    assert!(app.has("aucun compte n’y est connecté"));
    *app.github.access.lock().unwrap() = Ok(());
    app.click("Vérifier");
    assert!(app.has("GitHub est connecté."));
    app.click("Fermer");
    assert!(!app.has(icon) && !app.has("Connecter GitHub"));
    // Rien de cette connexion n'entre dans le projet.
    assert_eq!(app.last_event().seq, before);
}

#[test]
fn every_new_control_has_its_own_name() {
    let screens: [(Options, &[&str]); 4] = [
        (Options::default(), &[PLAN]),
        (Options::default(), &[PLAN, "Modifier"]),
        (with_git(Err(Access::NoCli)), &[HOME]),
        (
            with_git(Ok(())),
            &[
                HOME,
                "Branche : pain-1-refaire-la-page-d-accueil, Demande n° 12, ouverte",
            ],
        ),
    ];
    for (options, clicks) in screens {
        let mut app = App::new(options);
        for name in clicks {
            app.click(name);
        }
        names_are_unique(&app);
    }
}

// --- Versions ---

fn started_by(launcher: FakeLauncher) -> (App, Arc<FakeLauncher>) {
    let launcher = Arc::new(launcher);
    let app = App::new(Options {
        launcher: Some(launcher.clone()),
        ..Options::default()
    });
    (app, launcher)
}

#[test]
fn a_new_version_is_offered_installed_and_told() {
    let (mut app, launcher) = started_by(FakeLauncher::new(&["0.1.0"], &["0.2.0", "0.1.0"]));
    assert!(app.has("TrackStorm 0.2.0"));
    let notes = app.opened_by_a_click_on("Nouveautés de la 0.2.0");
    assert!(notes[0].ends_with("/releases/tag/v0.2.0"), "{notes:?}");

    let gate = launcher.gate.lock().unwrap();
    app.node("Installer la 0.2.0").click();
    app.until("Installation en cours", |app| app.has("Installation…"));
    drop(gate);
    app.settle();
    assert!(!app.has("Installation…"));
    assert!(app.has("TrackStorm 0.2.0 est installé. Il servira à la prochaine ouverture."));
    app.pass(20.0);
    assert!(app.has("est installé"), "on regardait peut-être ailleurs");
    app.click("Fermer le message");
    assert!(!app.has("0.2.0"));
}

#[test]
fn an_offer_can_wait_and_a_failure_says_why() {
    let mut launcher = FakeLauncher::new(&["0.1.0"], &["0.2.0"]);
    launcher.broken = true;
    let (mut app, _) = started_by(launcher);
    app.click("Installer la 0.2.0");
    assert!(app.has("Rien n’a été installé."));
    assert!(app.has("Nouvelle version"), "on peut réessayer");
    app.click("Plus tard");
    assert!(!app.has("Nouvelle version"));
}

#[test]
fn versions_are_chosen_added_and_removed_in_their_window() {
    let launcher = FakeLauncher::new(&["0.0.9", "0.1.0"], &["1.0.0", "0.1.0"]);
    let (mut app, launcher) = started_by(launcher);
    assert!(!app.has("Nouvelle version"), "une majeure se choisit");
    app.click("Réglages");
    app.reach("Versions de TrackStorm");
    app.click("Versions de TrackStorm");

    app.click("Ouvrir la 0.0.9 par défaut");
    let default = || launcher.settings.lock().unwrap().default.clone();
    assert_eq!(default(), Some(version("0.0.9")));
    app.click("Installer la 1.0.0");
    assert!(app.has("est installé, à côté des autres versions."));
    app.click("Toujours ouvrir la plus récente");
    assert_eq!(default(), None);
    app.click("Retirer la 0.0.9");
    assert!(app.has("TrackStorm 0.0.9 est retiré."));
    let left = launcher.installed().unwrap();
    let left: Vec<_> = left.iter().map(|i| i.version.to_string()).collect();
    assert_eq!(left, ["0.1.0", "1.0.0"]);
    assert!(!app.has("Retirer la 0.1.0"), "celle qui tourne reste");

    app.click("Chercher une nouvelle version chaque jour");
    assert!(!launcher.settings.lock().unwrap().check_updates);
    app.press(Key::Escape);
    assert!(!app.has("Toujours ouvrir la plus récente"));
}

#[test]
fn without_a_launcher_nothing_speaks_of_versions() {
    let mut app = App::new(Options::default());
    app.click("Réglages");
    assert!(!app.has("Versions de TrackStorm"));
}

#[test]
fn a_project_too_recent_leads_to_the_versions() {
    let mut app = App::new(Options {
        demo: false,
        launcher: Some(Arc::new(FakeLauncher::new(&["0.1.0"], &["1.0.0"]))),
        ..Options::default()
    });
    let path = app.dir.path().join("Demain.trackstorm");
    std::fs::copy("../trackstorm-store/tests/data/format-1.trackstorm", &path).unwrap();
    let base = rusqlite::Connection::open(&path).unwrap();
    let later = "UPDATE schema_version SET version = 99";
    base.execute_batch(later).unwrap();
    drop(base);
    *app.files.0.lock().unwrap() = Some(path);
    app.click("Ouvrir un projet");
    app.until("les versions", |app| app.has("Versions de TrackStorm"));
    app.click("Versions de TrackStorm");
    app.until("la suivante", |app| app.has("Installer la 1.0.0"));
}
