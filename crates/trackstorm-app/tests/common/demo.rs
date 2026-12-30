//! Un projet d'exemple qui montre tout : un site de boulangerie tenu par trois agents. Sert aux
//! captures de référence et à l'exemple `demo`.

use std::path::Path;
use trackstorm_core::{
    Actor, Command, MAX_BATCH, Millis, NewEvidence, NewImage, NewSession, NewTask, Priority,
    SessionId, Target, TaskId,
};
use trackstorm_git::{BranchState, Branches, PullRequest, PullState};
use trackstorm_store::{Location, Store};

const MINUTE: Millis = 60_000;
const DAY: Millis = 24 * 60 * MINUTE;

/// Couleurs d'une fausse capture.
type Ink = [u8; 3];
const PAPER: Ink = [252, 249, 244];
const CRUST: Ink = [178, 106, 52];
const DOUGH: Ink = [240, 222, 196];
const COAL: Ink = [58, 46, 40];
const MIST: Ink = [226, 216, 204];
const LEAF: Ink = [112, 140, 96];

struct Canvas(image::RgbImage);

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self(image::RgbImage::from_pixel(
            width,
            height,
            image::Rgb(PAPER),
        ))
    }

    fn fill(&mut self, [x, y, w, h]: [u32; 4], ink: Ink) -> &mut Self {
        for px in x..(x + w).min(self.0.width()) {
            for py in y..(y + h).min(self.0.height()) {
                self.0.put_pixel(px, py, image::Rgb(ink));
            }
        }
        self
    }

    fn disc(&mut self, [cx, cy, r]: [i64; 3], ink: Ink) -> &mut Self {
        for (x, y, pixel) in self.0.enumerate_pixels_mut() {
            let (dx, dy) = (i64::from(x) - cx, i64::from(y) - cy);
            if dx * dx + dy * dy <= r * r {
                *pixel = image::Rgb(ink);
            }
        }
        self
    }

    fn captioned(&self, caption: &str) -> NewImage {
        let mut bytes = std::io::Cursor::new(Vec::new());
        self.0
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let prepared = trackstorm_image::prepare(bytes.get_ref()).unwrap();
        prepared.captioned(caption)
    }
}

/// La page d'accueil du site, dessinée à gros traits.
fn home_page(caption: &str) -> NewImage {
    let mut c = Canvas::new(960, 600);
    c.fill([0, 0, 960, 64], [255, 255, 255])
        .disc([44, 32, 15], CRUST)
        .fill([72, 26, 130, 13], COAL)
        .fill([640, 27, 64, 10], MIST)
        .fill([728, 27, 64, 10], MIST)
        .fill([820, 17, 108, 30], CRUST)
        .fill([0, 64, 960, 300], DOUGH)
        .fill([60, 140, 340, 30], COAL)
        .fill([60, 184, 250, 30], COAL)
        .fill([60, 238, 300, 11], CRUST)
        .fill([60, 278, 150, 40], CRUST)
        .disc([720, 214, 112], CRUST)
        .disc([720, 214, 84], [204, 138, 76])
        .fill([664, 160, 112, 9], DOUGH)
        .fill([650, 206, 140, 9], DOUGH)
        .fill([664, 252, 112, 9], DOUGH);
    for i in 0..3 {
        let x = 60 + i * 290;
        c.fill([x, 400, 260, 170], [255, 255, 255])
            .fill(
                [x, 400, 260, 96],
                [DOUGH, [214, 226, 206], [236, 208, 178]][i as usize],
            )
            .fill([x + 18, 514, 140, 11], COAL)
            .fill([x + 18, 538, 90, 10], MIST);
    }
    c.captioned(caption)
}

/// La même page au téléphone.
fn phone(caption: &str) -> NewImage {
    let mut c = Canvas::new(960, 600);
    c.fill([0, 0, 960, 600], [236, 230, 222])
        .fill([340, 20, 280, 580], COAL)
        .fill([352, 40, 256, 560], PAPER)
        .fill([352, 40, 256, 48], [255, 255, 255])
        .disc([380, 64, 11], CRUST)
        .fill([400, 59, 90, 10], COAL)
        .fill([352, 88, 256, 260], DOUGH)
        .disc([480, 190, 66], CRUST)
        .disc([480, 190, 48], [204, 138, 76])
        .fill([376, 280, 208, 16], COAL)
        .fill([376, 306, 130, 12], CRUST)
        .fill([376, 372, 208, 44], CRUST)
        .fill([376, 436, 208, 120], [255, 255, 255]);
    c.captioned(caption)
}

fn basket(caption: &str) -> NewImage {
    let mut c = Canvas::new(960, 600);
    c.fill([60, 50, 220, 24], COAL);
    for i in 0..3 {
        let y = 110 + i * 120;
        c.fill([60, y, 520, 100], [255, 255, 255])
            .fill(
                [76, y + 14, 72, 72],
                [DOUGH, [214, 226, 206], [236, 208, 178]][i as usize],
            )
            .fill([170, y + 28, 180, 12], COAL)
            .fill([170, y + 56, 110, 10], MIST)
            .fill([500, y + 42, 54, 14], CRUST);
    }
    c.fill([640, 110, 260, 260], [255, 255, 255])
        .fill([664, 138, 120, 12], COAL)
        .fill([664, 176, 212, 10], MIST)
        .fill([664, 204, 212, 10], MIST)
        .fill([664, 300, 212, 46], LEAF);
    c.captioned(caption)
}

/// Raconte l'histoire du projet, chaque geste à son heure.
struct Teller {
    store: Store,
    /// Écart entre l'horloge de la machine et celle de l'histoire.
    at: Millis,
    english: bool,
}

impl Teller {
    fn t(&self, fr: &str, en: &str) -> String {
        if self.english { en } else { fr }.to_owned()
    }

    /// `ago` avant la fin de l'histoire.
    fn ago(&mut self, ago: Millis) -> &mut Self {
        self.store.shift_clock(self.at - ago);
        self.at = ago;
        self
    }

    fn tell(&mut self, by: &Actor, command: Command) -> Vec<TaskId> {
        let done = self.store.execute(by, &command, None).unwrap();
        done.created_tasks()
    }

    fn agent(&mut self, label: &str, client: &str, model: &str) -> SessionId {
        let session = Command::RegisterSession(NewSession {
            label: label.into(),
            client: Some(client.into()),
            model: Some(model.into()),
            opened_by: "Ana".into(),
            ..NewSession::default()
        });
        let ana = Actor::Human("Ana".into());
        let done = self.store.execute(&ana, &session, None).unwrap();
        done.created_session().unwrap()
    }
}

fn date(now: Millis, offset: i64) -> Option<String> {
    let at = jiff::Timestamp::from_millisecond(now + offset * DAY).unwrap();
    Some(jiff::tz::Offset::UTC.to_datetime(at).date().to_string())
}

fn shown(criterion: i64, observed: String) -> NewEvidence {
    NewEvidence {
        criterion,
        observed,
        limits: String::new(),
        link: String::new(),
    }
}

fn claim(task: TaskId, scope: String) -> Command {
    Command::Claim {
        task,
        scope,
        reason: String::new(),
        branch: String::new(),
    }
}

fn note(task: TaskId, text: String, next_step: String, images: Vec<NewImage>) -> Command {
    Command::Note {
        task,
        text,
        next_step,
        corrects: None,
        images,
    }
}

/// Le dépôt du projet d'exemple.
pub const REPOSITORY: &str = "https://github.com/exemple/boulangerie";

/// Ce que GitHub répondrait pour ses branches.
pub fn branches(names: &[String]) -> Branches {
    let state = |name: &String| {
        let number = name.split('-').nth(1).and_then(|n| n.parse().ok());
        let pull = |number, state| Some(PullRequest { number, state });
        let (exists, pull_request) = match number {
            Some(1) => (true, pull(12, PullState::Open)),
            Some(2) => (true, pull(14, PullState::Draft)),
            Some(3) => (true, None),
            Some(6) => (false, pull(9, PullState::Merged)),
            _ => (false, None),
        };
        BranchState {
            exists,
            pull_request,
        }
    };
    names.iter().map(|n| (n.clone(), state(n))).collect()
}

fn plan_text(s: &Teller, second: bool) -> String {
    let mut plan = s.t(
        "# Ouvrir avant l’Épiphanie\n\nLe site remplace la page de l’annuaire. On ouvre le \
         **8 janvier**, avec le retrait en boutique seulement.\n\n## Étapes\n\n\
         - [x] Page d’accueil et horaires\n- [ ] Panier et paiement\n- [ ] Commande pour le \
         lendemain\n- [ ] Adresse du site, puis ouverture\n\n## Choix faits\n\n",
        "# Open before Epiphany\n\nThe website replaces the page in the directory. We open on \
         **January 8**, with pickup at the shop only.\n\n## Steps\n\n\
         - [x] Home page and opening hours\n- [ ] Basket and payment\n- [ ] Orders for the next \
         day\n- [ ] Website address, then opening\n\n## Choices made\n\n",
    );
    plan.push_str(&if second {
        s.t(
            "- Pas de livraison la première année.\n- Les prix se changent sans toucher au code, \
             dans `prix.toml`.\n\n## À décider\n\n1. Le service de paiement\n2. Qui répond aux \
             messages le dimanche",
            "- No delivery in the first year.\n- Prices change without touching the code, in \
             `prices.toml`.\n\n## To decide\n\n1. The payment service\n2. Who answers messages \
             on Sundays",
        )
    } else {
        s.t(
            "- Pas de livraison la première année.",
            "- No delivery in the first year.",
        )
    });
    plan
}

/// Écrit le projet dans un nouveau fichier. `now` est l'heure de la fin de l'histoire. `git` : il a
/// un dépôt, donc des branches.
pub fn create(path: &Path, now: Millis, english: bool, git: bool) {
    let machine = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as Millis;
    let location = Location::Sqlite(path.to_owned());
    let (name, prefix) = if english {
        ("Bakery website", "BAKE")
    } else {
        ("Site de la boulangerie", "PAIN")
    };
    let day = |offset| date(now, offset);
    let mut store = Store::create(&location, name, prefix, "", "Ana").unwrap();
    store.shift_clock(now - machine);
    let mut s = Teller {
        store,
        at: 0,
        english,
    };
    let ana = Actor::Human("Ana".into());

    s.ago(26 * 60 * MINUTE);
    if git {
        let repository = REPOSITORY.to_owned();
        s.tell(&ana, Command::LinkRepository { repository });
    }
    let text = plan_text(&s, false);
    s.tell(
        &ana,
        Command::WritePlan {
            text,
            expected: None,
            reason: String::new(),
        },
    );
    let photos = s.agent("Photos", "Codex", "gpt-5");
    let shop = s.t("Boutique", "Shop");
    let content = s.t("Contenu", "Content");
    let launch = s.t("Mise en ligne", "Launch");
    let task = |title: String, group: &str, priority, due, criteria: Vec<String>| NewTask {
        title,
        group: group.to_owned(),
        priority,
        due,
        criteria,
        ..NewTask::default()
    };
    let plan = vec![
        NewTask {
            description: s.t(
                "Une page qui donne faim : la photo du jour, les horaires, et un bouton pour commander.",
                "A page that makes you hungry: today's photo, opening hours, and an order button.",
            ),
            tags: vec![s.t("accueil", "home")],
            ..task(
                s.t("Refaire la page d’accueil", "Redesign the home page"),
                &shop,
                Priority::P1,
                day(0),
                vec![
                    s.t("La page s’affiche en moins d’une seconde", "The page loads in under a second"),
                    s.t("Elle se lit bien sur un téléphone", "It reads well on a phone"),
                    s.t("Le bouton pour commander se voit tout de suite", "The order button stands out"),
                ],
            )
        },
        task(
            s.t("Panier et paiement", "Basket and payment"),
            &shop,
            Priority::P0,
            day(2),
            vec![
                s.t("Un achat d’essai va jusqu’au reçu", "A test purchase reaches the receipt"),
                s.t("Une carte refusée ne vide pas le panier", "A declined card keeps the basket"),
            ],
        ),
        task(
            s.t("Prendre commande pour le lendemain", "Order for the next day"),
            &shop,
            Priority::P1,
            day(4),
            vec![s.t("On ne peut plus commander après 20 h", "No orders after 8 pm")],
        ),
        task(
            s.t("Photos des pains", "Bread photos"),
            &content,
            Priority::P2,
            day(-1),
            vec![
                s.t("Douze photos au même format", "Twelve photos in the same format"),
                s.t("Chaque photo pèse moins de 200 Ko", "Each photo weighs under 200 KB"),
            ],
        ),
        task(
            s.t("Écrire l’histoire de la maison", "Write the story of the bakery"),
            &content,
            Priority::P3,
            None,
            vec![],
        ),
        task(
            s.t("Horaires des fêtes", "Holiday opening hours"),
            &content,
            Priority::P1,
            day(1),
            vec![s.t("Les horaires du 31 et du 1er sont justes", "Dec 31 and Jan 1 are right")],
        ),
        task(
            s.t("Choisir l’adresse du site", "Choose the website address"),
            &launch,
            Priority::P1,
            day(3),
            vec![],
        ),
        task(
            s.t("Ouvrir le site au public", "Open the site to the public"),
            &launch,
            Priority::P2,
            day(11),
            vec![s.t("Le site répond à son adresse", "The site answers at its address")],
        ),
    ];
    let ids = s.tell(&ana, Command::CreateTasks(plan));
    let [home, pay, order, bread, story, hours, address, open] = ids[..] else {
        unreachable!("eight tasks");
    };
    let link = trackstorm_core::TaskPatch {
        add_requires: vec![pay, address],
        ..trackstorm_core::TaskPatch::default()
    };
    s.tell(
        &ana,
        Command::UpdateTask {
            task: open,
            patch: link,
            expected: None,
            reason: String::new(),
        },
    );

    // Hier : les photos, laissées en plan.
    s.ago(25 * 60 * MINUTE);
    let photos = Actor::Agent(photos);
    let scope = s.t("Tri et recadrage", "Sorting and cropping");
    s.tell(&photos, claim(bread, scope));
    s.ago(24 * 60 * MINUTE);
    let text = s.t(
        "Sept photos recadrées sur douze.",
        "Seven of twelve photos cropped.",
    );
    let next = s.t(
        "Recadrer les cinq pains spéciaux, puis réduire leur poids.",
        "Crop the five specialty breads, then reduce their size.",
    );
    s.tell(&photos, note(bread, text, next, vec![]));

    // Ce soir.
    s.ago(170 * MINUTE);
    let (site, till) = (s.t("Vitrine", "Storefront"), s.t("Paiement", "Payments"));
    let site = Actor::Agent(s.agent(&site, "Claude Code", "claude-opus-5-6"));
    let till = Actor::Agent(s.agent(&till, "Claude Code", "claude-sonnet-5-6"));
    s.ago(165 * MINUTE);
    let scope = s.t("Mise en page et textes", "Layout and copy");
    s.tell(&site, claim(home, scope));
    s.ago(150 * MINUTE);
    let scope = s.t("Du panier au reçu", "From basket to receipt");
    s.tell(&till, claim(pay, scope));
    s.ago(130 * MINUTE);
    let expected = s.store.project().plan.as_ref().map(|p| p.seq);
    let text = plan_text(&s, true);
    let reason = s.t(
        "Ajout de ce qui reste à décider",
        "Added what is still to be decided",
    );
    s.tell(
        &site,
        Command::WritePlan {
            text,
            expected,
            reason,
        },
    );
    s.ago(121 * MINUTE);
    let caption = s.t("Premier essai de la page", "First take on the page");
    let text = s.t(
        "La photo du jour prend toute la largeur. Le bouton orange mène à la commande.",
        "Today's photo spans the page. The orange button leads to the order.",
    );
    let next = s.t("Vérifier sur un téléphone.", "Check on a phone.");
    s.tell(&site, note(home, text, next, vec![home_page(&caption)]));
    s.ago(96 * MINUTE);
    let caption = s.t(
        "Le panier, avec trois articles",
        "The basket, with three items",
    );
    let text = s.t(
        "Le panier garde ses articles d’une visite à l’autre.",
        "The basket keeps its items between visits.",
    );
    s.tell(
        &till,
        note(pay, text, String::new(), vec![basket(&caption)]),
    );
    s.ago(74 * MINUTE);
    let text = s.t(
        "Plus grande, la photo du pain ?",
        "Could the bread photo be bigger?",
    );
    s.tell(&ana, Command::Message { task: home, text });
    s.ago(58 * MINUTE);
    let caption = s.t("La même page sur un téléphone", "The same page on a phone");
    let text = s.t(
        "Photo agrandie, et version téléphone en place.",
        "Photo enlarged, and the phone version is in place.",
    );
    s.tell(
        &site,
        note(home, text, String::new(), vec![phone(&caption)]),
    );
    s.ago(52 * MINUTE);
    let sub = |title: String, criterion: String| NewTask {
        title,
        parent: Some(Target::Task(pay)),
        criteria: vec![criterion],
        ..NewTask::default()
    };
    let parts = vec![
        sub(
            s.t("Panier", "Basket"),
            s.t("On peut changer les quantités", "Quantities can be changed"),
        ),
        sub(
            s.t("Paiement par carte", "Card payment"),
            s.t("Une carte d’essai est acceptée", "A test card is accepted"),
        ),
        sub(
            s.t("Reçu par e-mail", "Receipt by e-mail"),
            s.t(
                "Le reçu arrive en une minute",
                "The receipt arrives within a minute",
            ),
        ),
    ];
    let parts = s.tell(&till, Command::CreateTasks(parts));
    s.tell(&till, claim(parts[0], String::new()));
    let summary = s.t("Le panier est prêt.", "The basket is ready.");
    let seen = s.t("Essayé de 0 à 40 pains", "Tried from 0 to 40 loaves");
    s.tell(
        &till,
        Command::Submit {
            task: parts[0],
            summary,
            evidence: vec![shown(1, seen)],
        },
    );
    s.tell(&till, claim(parts[1], String::new()));

    s.ago(41 * MINUTE);
    let scope = s.t("Les dates de fin d’année", "End-of-year dates");
    s.tell(&site, claim(hours, scope));
    let seen = s.t(
        "Relus avec la fiche de la boutique",
        "Checked against the shop's notes",
    );
    let summary = s.t(
        "Les horaires des fêtes sont affichés.",
        "Holiday hours are displayed.",
    );
    s.tell(
        &site,
        Command::Submit {
            task: hours,
            summary,
            evidence: vec![shown(1, seen)],
        },
    );
    s.ago(33 * MINUTE);
    let comment = s.t("Parfait.", "Perfect.");
    s.tell(
        &ana,
        Command::Close {
            task: hours,
            comment,
        },
    );

    s.ago(12 * MINUTE);
    let evidence = vec![
        shown(
            1,
            s.t(
                "0,6 seconde sur trois essais",
                "0.6 second over three tries",
            ),
        ),
        shown(
            2,
            s.t(
                "Lue sur un écran de 375 points",
                "Read on a 375-point screen",
            ),
        ),
        NewEvidence {
            limits: s.t(
                "Pas essayé avec un vrai client",
                "Not tried with a real customer",
            ),
            ..shown(
                3,
                s.t(
                    "Seul élément orange de la page",
                    "The only orange item on the page",
                ),
            )
        },
    ];
    let summary = s.t(
        "La page d’accueil est prête, sur ordinateur et sur téléphone.",
        "The home page is ready, on desktop and phone.",
    );
    s.tell(
        &site,
        Command::Submit {
            task: home,
            summary,
            evidence,
        },
    );
    s.ago(8 * MINUTE);
    let scope = s.t("Le choix de la date", "Picking the date");
    s.tell(&site, claim(order, scope));
    let text = s.t(
        "Le calendrier propose les six prochains jours.",
        "The calendar offers the next six days.",
    );
    s.tell(&site, note(order, text, String::new(), vec![]));
    s.ago(5 * MINUTE);
    let text = s.t(
        "Quel service de paiement veux-tu ? Le premier prend 1,4 % par achat, le second demande un contrat avec ta banque.",
        "Which payment service do you want? The first takes 1.4% per purchase, the second needs a contract with your bank.",
    );
    let options = vec![
        s.t("Le plus simple", "The simplest one"),
        s.t("Celui de ma banque", "My bank's"),
    ];
    s.tell(
        &till,
        Command::Ask {
            task: pay,
            text,
            options,
            blocking: true,
        },
    );
    s.ago(2 * MINUTE);
    let text = s.t(
        "Un pain choisi le soir est prêt le matin.",
        "Bread picked at night is ready in the morning.",
    );
    s.tell(&site, note(order, text, String::new(), vec![]));
    s.ago(0);
    let present: Vec<_> = [&site, &till]
        .iter()
        .filter_map(|a| match a {
            Actor::Agent(id) => Some(*id),
            Actor::Human(_) => None,
        })
        .collect();
    s.store.touch_sessions(&present, true).unwrap();
    let _ = story;
}

/// Ajoute beaucoup de tâches au projet, pour mesurer : un quart commencé, avec des nouvelles.
pub fn fill(path: &Path, now: Millis, tasks: usize, journal: i64) {
    let machine = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as Millis;
    let mut store = Store::open(&Location::Sqlite(path.to_owned())).unwrap();
    store.shift_clock(now - machine);
    let agent = store.project().sessions.values().last().unwrap().id;
    let agent = Actor::Agent(agent);
    let priorities = [Priority::P2, Priority::P1, Priority::P3, Priority::P0];
    for batch in 0..tasks.div_ceil(MAX_BATCH) {
        let new = (0..MAX_BATCH).map(|i| {
            let n = batch * MAX_BATCH + i;
            NewTask {
                title: format!("Tâche numéro {n} du lot {batch}"),
                group: format!("Lot {}", batch / 2),
                priority: priorities[n % 4],
                due: date(now, (n % 40) as i64),
                criteria: vec!["Elle marche".into(), "Elle est relue".into()],
                ..NewTask::default()
            }
        });
        let done = store.execute(&agent, &Command::CreateTasks(new.collect()), None);
        let created = done.unwrap().created_tasks();
        for task in created.into_iter().step_by(4) {
            store
                .execute(&agent, &claim(task, String::new()), None)
                .unwrap();
            let text = "Première version en place, reste à la relire.".into();
            store
                .execute(&agent, &note(task, text, String::new(), vec![]), None)
                .unwrap();
        }
    }
    let mut all: Vec<_> = store.project().all_tasks().collect();
    all.retain(|t| t.title.starts_with("Tâche numéro"));
    all.sort_by_key(|t| t.title != "Tâche numéro 3 du lot 0");
    let all: Vec<_> = all.into_iter().map(|t| t.id).collect();
    for n in 0.. {
        if store.project().last_seq >= journal {
            break;
        }
        // Un dixième du journal tient dans une seule fiche : c'est la plus lourde à dessiner.
        let task = all[if n % 10 == 0 { 0 } else { n * 7 % all.len() }];
        let text = format!("Étape {n} faite, et regardée sur deux tailles de fenêtre.");
        let done = store.execute(&agent, &note(task, text, String::new(), vec![]), None);
        done.unwrap();
    }
}
