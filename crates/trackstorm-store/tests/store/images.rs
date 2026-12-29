//! Les captures vivent dans le projet : elles le suivent partout, et s'en vont pour de bon.

use crate::fixture::*;
use trackstorm_core::*;
use trackstorm_store::{EventFilter, ExecuteError, Location, Store};

const FIRST: &[u8] = b"\xff\xd8premiere-capture\x00\x01";
const SECOND: &[u8] = b"\xff\xd8seconde-capture\x00\x02";

fn images_of(store: &mut Store) -> Vec<Image> {
    let filter = EventFilter {
        limit: 1_000,
        ..Default::default()
    };
    let events = store.events(&filter).unwrap().into_iter();
    let images = events.filter_map(|e| match e.body {
        EventBody::Progress { images, .. } => Some(images),
        _ => None,
    });
    images.flatten().collect()
}

fn read(store: &mut Store, number: i64) -> Option<(ImageFormat, Vec<u8>)> {
    let image = store.image(number).unwrap()?;
    Some((image.format, image.data))
}

#[test]
fn a_capture_is_read_back_from_any_connection() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let task = create_task(&mut store, &a, new_task("Afficher"));
        let request = Some(RequestId::new());
        let command = report(task, "L'accueil", FIRST);
        store.execute(&a, &command, request).unwrap();
        // Après une coupure, la même demande ne range pas l'image deux fois.
        let mut other = Store::open(&place.location).unwrap();
        assert!(other.execute(&a, &command, request).unwrap().replayed);
        run(&mut other, &a, report(task, "La suite", SECOND));
        assert_eq!(read(&mut store, 1), Some((ImageFormat::Jpeg, FIRST.into())));
        assert_eq!(
            read(&mut store, 2),
            Some((ImageFormat::Jpeg, SECOND.into()))
        );
        assert_eq!(read(&mut store, 3), None);
        store.refresh().unwrap();
        let captions: Vec<_> = images_of(&mut store)
            .into_iter()
            .map(|i| i.caption)
            .collect();
        assert_eq!(captions, ["L'accueil", "La suite"]);
    }
}

#[test]
fn a_refused_report_leaves_no_capture() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let task = create_task(&mut store, &a, new_task("Afficher"));
        refused(&mut store, &a, report(task, "", FIRST));
        assert_eq!(store.image(1).unwrap(), None);
        assert_eq!(store.project().next_image, 1);
    }
}

#[test]
fn captures_follow_a_backup() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let task = create_task(&mut store, &a, new_task("Afficher"));
        run(&mut store, &a, report(task, "Une", FIRST));
        run(&mut store, &a, report(task, "Deux", SECOND));
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copie.trackstorm");
        Store::backup(&place.location, &copy).unwrap();
        let mut copy = Store::open(&Location::Sqlite(copy)).unwrap();
        assert_eq!(copy.project(), store.project());
        for number in [1, 2] {
            assert_eq!(read(&mut copy, number), read(&mut store, number));
        }
    }
}

#[test]
fn a_removed_capture_is_nowhere_left() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let task = create_task(&mut store, &a, new_task("Afficher"));
        run(
            &mut store,
            &a,
            report(task, "Un mot de passe visible", FIRST),
        );
        run(&mut store, &a, report(task, "La suite", SECOND));

        let by_agent = store.remove_image(&a, 1, "");
        assert!(matches!(
            by_agent,
            Err(ExecuteError::Refused(Refusal::HumanOnly(_)))
        ));
        let done = store.remove_image(&lea(), 1, " Mot de passe ").unwrap();
        assert_eq!(done.erased_from_storage, !store.is_shared());
        assert_eq!(store.image(1).unwrap(), None);
        assert!(store.image(2).unwrap().is_some());
        let removed: Vec<_> = images_of(&mut store).iter().map(|i| i.removed).collect();
        assert_eq!(removed, [true, false]);
        let filter = EventFilter {
            task: Some(task),
            newest_first: true,
            limit: 1,
            ..Default::default()
        };
        let last = store.events(&filter).unwrap().pop().unwrap();
        let reason = "Mot de passe".into();
        assert_eq!(last.body, EventBody::ImageRemoved { number: 1, reason });
        assert_eq!(last.by, Author::from(&lea()));
        for number in [1, 3] {
            assert!(matches!(
                store.remove_image(&lea(), number, ""),
                Err(ExecuteError::Refused(Refusal::UnknownImage(n))) if n == number
            ));
        }
        assert_eq!(
            Store::open(&place.location).unwrap().project(),
            store.project()
        );
        if !store.is_shared() {
            for suffix in ["", "-wal"] {
                let bytes = std::fs::read(format!("{}{suffix}", place.url)).unwrap_or_default();
                let has = |text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
                assert!(!has(b"premiere-capture"), "encore dans le fichier{suffix}");
            }
        }
    }
}
