//! Lister, télécharger, vérifier, installer : contre un serveur local qui répond comme GitHub.

use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Cursor, Write},
    net::TcpListener,
    thread,
};
use trackstorm_versions::{
    CHECKSUMS, InstallFolder, MANIFEST, Platform, ReleaseClient, Version, VersionError, origin,
};

const ARCHIVE: &str = "TrackStorm-windows-x86_64.zip";
const TOML: &str = "version = \"0.2.0\"\nformat = 2\nmin_launcher = \"0.1.0\"\n";

fn archive() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, content) in [(MANIFEST, TOML), ("trackstorm.exe", "programme")] {
        zip.start_file(format!("TrackStorm/{name}"), options)
            .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Sert ces fichiers jusqu'à la fin de l'essai, et rend l'adresse de la liste des versions.
fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let here = format!("http://{}", listener.local_addr().unwrap());
    let asset = |(name, _): &(&str, _)| {
        format!(r#"{{"name":"{name}","browser_download_url":"{here}/{name}"}}"#)
    };
    let assets: Vec<_> = files.iter().map(asset).collect();
    let list = format!(
        r#"[{{"tag_name":"v0.2.0","assets":[{}]}},{{"tag_name":"v0.1.0","assets":[]}}]"#,
        assets.join(",")
    );
    let mut answers: HashMap<_, _> = files.into_iter().collect();
    answers.insert("releases", list.into_bytes());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while !lines.next().unwrap().unwrap().is_empty() {}
            let path = request.split([' ', '?']).nth(1).unwrap();
            let body = &answers[path.trim_start_matches('/')];
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    format!("{here}/releases")
}

fn sums(archive: &[u8]) -> Vec<u8> {
    let digest = Sha256::digest(archive);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}  {ARCHIVE}\n").into_bytes()
}

fn install(files: Vec<(&'static str, Vec<u8>)>, home: &InstallFolder) -> Result<(), VersionError> {
    let client = ReleaseClient::reading(serve(files));
    let releases = client.fetch_releases()?;
    // La 0.1.0 d'avant le lanceur n'a pas de manifeste : elle n'est pas proposée.
    let versions: Vec<_> = releases.iter().map(|r| r.version.clone()).collect();
    assert_eq!(versions, [Version::new(0, 2, 0)]);
    client.install(home, &releases[0], Platform::WindowsX86_64)?;
    Ok(())
}

#[test]
fn a_published_version_is_installed_only_when_intact() {
    let dir = tempfile::tempdir().unwrap();
    let home = InstallFolder::new(dir.path());
    let files = |archive: Vec<u8>, sums| {
        vec![
            (ARCHIVE, archive),
            (MANIFEST, TOML.into()),
            (CHECKSUMS, sums),
        ]
    };
    let good = archive();

    let mut altered = good.clone();
    altered.push(0);
    let refused = install(files(altered, sums(&good)), &home);
    // Une fois la clé du projet compilée, une version sans signature est refusée avant même cela.
    let signature_required = origin("", None).is_err();
    match refused {
        Err(VersionError::Signature) if signature_required => return,
        Err(VersionError::Checksum) if !signature_required => {}
        other => panic!("{other:?}"),
    }
    assert!(home.installed_versions().unwrap().is_empty());

    install(files(good.clone(), sums(&good)), &home).unwrap();
    let installed = home.installed_versions().unwrap();
    assert_eq!(installed[0].version, Version::new(0, 2, 0));
    let program = home.version_dir(&installed[0].version);
    assert!(program.join("trackstorm.exe").is_file());
}
