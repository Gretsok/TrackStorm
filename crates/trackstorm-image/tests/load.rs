//! Ce qui entre dans un projet est toujours une image propre, petite et droite.

use image::{DynamicImage, ImageBuffer, Rgb, Rgba};
use std::path::{Path, PathBuf};
use trackstorm_core::{ImageFormat, MAX_IMAGE_BYTES};
use trackstorm_image::{ImageError, MAX_SIDE, Prepared, load};

struct Desk(tempfile::TempDir);

impl Desk {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn save(&self, name: &str, image: impl Into<DynamicImage>) -> PathBuf {
        let path = self.path(name);
        image.into().save(&path).unwrap();
        path
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

/// Un faux écran : de grands aplats, comme une interface.
fn screen(width: u32, height: u32) -> DynamicImage {
    let color = |x, y| Rgb([(x / 200 * 40) as u8, (y / 100 * 30) as u8, 90]);
    ImageBuffer::from_fn(width, height, color).into()
}

/// Du bruit, que PNG ne sait pas réduire.
fn noise(width: u32, height: u32) -> DynamicImage {
    let mut seed = 7_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    ImageBuffer::from_fn(width, height, |_, _| Rgb([next(), next(), next()])).into()
}

/// Ce qu'on range se relit, à la taille annoncée.
#[track_caller]
fn reread(prepared: &Prepared) -> DynamicImage {
    assert!(prepared.data.len() <= MAX_IMAGE_BYTES);
    let format = match prepared.format {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
    };
    let image = image::load_from_memory_with_format(&prepared.data, format).unwrap();
    let size = (image.width(), image.height());
    assert_eq!(size, (prepared.width, prepared.height));
    image
}

fn error(path: &Path) -> ImageError {
    load(path).unwrap_err()
}

#[test]
fn a_screen_stays_sharp_and_a_large_one_is_reduced() {
    let desk = Desk::new();
    for name in ["ecran.png", "ecran.webp"] {
        let small = load(&desk.save(name, screen(800, 450))).unwrap();
        assert_eq!(small.format, ImageFormat::Png);
        assert_eq!(reread(&small).to_rgb8(), screen(800, 450).to_rgb8());
    }
    let large = load(&desk.save("grand.png", screen(3840, 2160))).unwrap();
    assert_eq!((large.width, large.height), (MAX_SIDE, 900));
    reread(&large);
    let photo = load(&desk.save("photo.jpg", screen(1000, 3000))).unwrap();
    assert_eq!((photo.width, photo.height), (533, MAX_SIDE));
}

#[test]
fn an_image_that_does_not_compress_is_still_light_enough() {
    let desk = Desk::new();
    let heavy = load(&desk.save("bruit.png", noise(1600, 1600))).unwrap();
    assert_eq!(heavy.format, ImageFormat::Jpeg);
    reread(&heavy);
}

#[test]
fn a_transparent_image_is_laid_on_white() {
    let desk = Desk::new();
    let glass = ImageBuffer::from_pixel(20, 10, Rgba([0_u8, 0, 0, 0]));
    let laid = load(&desk.save("verre.png", glass)).unwrap();
    assert_eq!(reread(&laid).to_rgb8().get_pixel(3, 3), &Rgb([255; 3]));
}

/// L'extension ne prouve rien : le contenu décide.
#[test]
fn only_an_image_is_accepted() {
    let desk = Desk::new();
    let text = desk.write("notes.png", b"mot de passe : 1234");
    assert_eq!(error(&text), ImageError::NotAnImage);
    let gif = desk.write("anime.png", b"GIF89a\x01\x00\x01\x00\x00\x00\x00;");
    assert_eq!(error(&gif), ImageError::NotAnImage);
    let whole = std::fs::read(desk.save("entier.png", screen(400, 300))).unwrap();
    let cut = desk.write("coupe.png", &whole[..whole.len() / 2]);
    assert_eq!(error(&cut), ImageError::NotAnImage);
    let renamed = desk.write("sans-extension", &whole);
    assert!(load(&renamed).is_ok());
}

#[test]
fn what_cannot_be_read_says_why() {
    let desk = Desk::new();
    assert_eq!(error(&desk.path("absente.png")), ImageError::NotFound);
    assert_eq!(error(desk.0.path()), ImageError::NotFound);
    let endless = desk.save("ruban.png", screen(20_001, 1));
    assert_eq!(error(&endless), ImageError::TooLarge);
    let heavy = desk.path("lourde.png");
    let file = std::fs::File::create(&heavy).unwrap();
    file.set_len(200 * 1024 * 1024).unwrap();
    assert_eq!(error(&heavy), ImageError::TooLarge);
}

/// Ouvrir un chemin de réseau enverrait l'identité Windows de la personne au serveur nommé.
#[cfg(windows)]
#[test]
fn a_network_path_is_never_opened() {
    for path in [
        r"\\serveur.invalid\partage\ecran.png",
        "//serveur.invalid/partage/ecran.png",
        r"\\?\UNC\serveur.invalid\partage\ecran.png",
        r"\\.\pipe\quelque-chose",
    ] {
        assert_eq!(error(Path::new(path)), ImageError::Network, "{path}");
    }
}

/// Un téléphone enregistre ses photos couchées, avec le sens et le lieu à côté.
#[test]
fn a_photo_is_turned_upright_and_loses_its_metadata() {
    let desk = Desk::new();
    let plain = std::fs::read(desk.save("plat.jpg", screen(60, 40))).unwrap();
    let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
    // Orientation (0x0112), un entier court : 6, un quart de tour à droite.
    exif.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0Paris");
    let mut turned = plain[..2].to_vec();
    turned.extend([0xff, 0xe1]);
    turned.extend((exif.len() as u16 + 2).to_be_bytes());
    turned.extend(exif);
    turned.extend(&plain[2..]);
    let photo = load(&desk.write("telephone.jpg", &turned)).unwrap();
    assert_eq!((photo.width, photo.height), (40, 60));
    assert!(!photo.data.windows(5).any(|w| w == b"Paris"));
}
