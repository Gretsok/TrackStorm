//! Une base partagée, avec un compte par personne.

use crate::fixture::*;
use std::time::{Duration, Instant};
use trackstorm_store::{EventFilter, Location, Store, member_grants};

#[test]
fn a_member_works_on_the_project_but_cannot_change_its_format() {
    let place = places().pop().unwrap();
    let Location::Postgres(owner) = &place.location else {
        return; // Pas de serveur PostgreSQL ici.
    };
    let mut store = create(&place);
    let task = create_task(&mut store, &lea(), new_task("Choisir le relais"));

    let role = format!("{}_malik", owner.database);
    let mut admin = postgres::Client::connect(&place.url, postgres::NoTls).unwrap();
    let account = format!("CREATE ROLE {role} LOGIN PASSWORD 'essai'");
    admin.batch_execute(&account).unwrap();
    let mut member = owner.clone();
    (member.user, member.password) = (role.clone(), "essai".into());
    let member = Location::Postgres(member);
    assert!(Store::open(&member).is_err(), "aucun droit encore");

    admin.batch_execute(&member_grants(&role)).unwrap();
    let mut theirs = Store::open(&member).unwrap();
    let agent = register(&mut theirs, "Agent de Malik");
    run(&mut theirs, &agent, claim(task));
    run(&mut theirs, &agent, report(task, "L'écran", b"image"));
    store.refresh().unwrap();
    assert_eq!(store.project().sessions.len(), 1);
    let refused = postgres::Client::connect(
        &place.url.replacen(
            &format!("{}:{}", owner.user, owner.password),
            &format!("{role}:essai"),
            1,
        ),
        postgres::NoTls,
    )
    .unwrap()
    .batch_execute("UPDATE schema_version SET version = 99");
    assert!(refused.is_err(), "le format appartient au responsable");

    drop(theirs);
    admin
        .batch_execute(&format!("DROP OWNED BY {role}; DROP ROLE {role}"))
        .unwrap();
}

/// Coupe les connexions au projet, sauf celle d'où l'on parle ; rend leur nombre.
fn cut(admin: &mut postgres::Client, condition: &str) -> usize {
    let sql = format!(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
         WHERE datname = current_database() AND pid <> pg_backend_pid() AND {condition}"
    );
    admin.query(&sql, &[]).unwrap().len()
}

#[test]
fn a_cut_connection_loses_nothing_and_writes_nothing_twice() {
    let place = places().pop().unwrap();
    let Location::Postgres(_) = &place.location else {
        return; // Pas de serveur PostgreSQL ici.
    };
    let mut store = create(&place);
    let task = create_task(&mut store, &lea(), new_task("Tenir pendant une coupure"));
    let mut admin = postgres::Client::connect(&place.url, postgres::NoTls).unwrap();

    // Entre deux gestes : le suivant se reconnecte, sans le dire.
    assert_eq!(cut(&mut admin, "true"), 1);
    run(
        &mut store,
        &lea(),
        report(task, "Après la coupure", b"image"),
    );
    assert_eq!(cut(&mut admin, "true"), 1);
    store.refresh().unwrap();

    // Au milieu d'une écriture : elle attend le verrou, sa connexion meurt, elle recommence.
    let mut holder = postgres::Client::connect(&place.url, postgres::NoTls).unwrap();
    let mut held = holder.transaction().unwrap();
    held.batch_execute("SELECT 1 FROM project FOR UPDATE")
        .unwrap();
    let writer = std::thread::spawn(move || {
        run(
            &mut store,
            &lea(),
            report(task, "Pendant la coupure", b"image"),
        );
        store
    });
    let start = Instant::now();
    while cut(&mut admin, "wait_event_type = 'Lock'") == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "elle n'attend pas"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    held.rollback().unwrap();
    let mut store = writer.join().unwrap();

    let all = EventFilter {
        kinds: vec!["progress".into()],
        limit: 100,
        ..Default::default()
    };
    assert_eq!(store.events(&all).unwrap().len(), 2, "une fois chacune");
    let mut fresh = Store::open(&place.location).unwrap();
    assert_eq!(fresh.project(), store.project());
    assert_eq!(fresh.events(&all).unwrap().len(), 2);
}
