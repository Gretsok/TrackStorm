//! Une base partagée, avec un compte par personne.

use crate::fixture::*;
use trackstorm_store::{Location, Store, member_grants};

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
