//! Les icônes des fichiers de l'application, tirées du dessin de la fenêtre.
//!
//! `UPDATE_SNAPSHOTS=1 cargo test -p trackstorm-app --test icons` les régénère.

use image::{ImageFormat, RgbaImage};
use std::{io::Cursor, path::Path};
use trackstorm_app::icons::app_icon;

fn png(side: usize) -> Vec<u8> {
    let icon = app_icon(side);
    let picture = RgbaImage::from_raw(icon.width, icon.height, icon.rgba).unwrap();
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Un fichier `.ico` : une table des tailles, puis les images PNG bout à bout.
fn ico(sides: &[usize]) -> Vec<u8> {
    let pictures: Vec<Vec<u8>> = sides.iter().map(|side| png(*side)).collect();
    let mut file = vec![0, 0, 1, 0];
    file.extend((sides.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sides.len();
    for (side, picture) in sides.iter().zip(&pictures) {
        let side = (side % 256) as u8; // 256 s'écrit 0.
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((offset as u32).to_le_bytes());
        offset += picture.len();
    }
    file.extend(pictures.concat());
    file
}

/// Les pixels, et non les octets : la compression change d'une version à l'autre.
fn pixels(file: &[u8]) -> RgbaImage {
    image::load_from_memory(file).unwrap().to_rgba8()
}

#[test]
fn the_files_show_the_same_icon_as_the_window() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let (large, windows) = (assets.join("icon.png"), assets.join("icon.ico"));
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&large, png(1024)).unwrap();
        std::fs::write(&windows, ico(&[16, 24, 32, 48, 64, 256])).unwrap();
    }
    assert_eq!(pixels(&std::fs::read(large).unwrap()), pixels(&png(1024)));
    let windows = std::fs::read(windows).unwrap();
    assert!(windows.starts_with(&[0, 0, 1, 0, 6, 0]), "six tailles");
    let biggest = windows.windows(8).rposition(|b| b == b"\x89PNG\r\n\x1a\n");
    assert_eq!(pixels(&windows[biggest.unwrap()..]), pixels(&png(256)));
}
