//! Prépare une capture avant de la ranger dans un projet : contrôle que c'est une image, la
//! redresse, la réduit et l'écrit à neuf.
//!
//! On ne garde jamais le fichier reçu : le réécrire retire ce qu'il porte en plus (le lieu d'une
//! photo, par exemple), et ce que l'application lira plus tard vient toujours d'ici.

use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, Limits, RgbImage,
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::FilterType,
    metadata::Orientation,
};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use trackstorm_core::{ImageFormat, MAX_IMAGE_BYTES, NewImage};

/// Côté le plus long d'une capture rangée : le texte d'un écran s'y lit encore.
pub const MAX_SIDE: u32 = 1_600;

/// Ce qu'on accepte de lire : au-delà, ce n'est plus une capture d'écran.
const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
const MAX_READ_SIDE: u32 = 20_000;
const MAX_MEMORY: u64 = 512 * 1024 * 1024;

/// Un écran tient en PNG, sans perte. Au-delà de ce poids c'est plutôt une photo, et JPEG la rend
/// bien plus légère.
const MAX_PNG_BYTES: usize = 512 * 1024;
const JPEG_QUALITIES: [u8; 3] = [88, 75, 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// Aucun fichier à cet endroit.
    NotFound,
    /// Le fichier est là, mais on ne peut pas le lire.
    Unreadable,
    /// Un chemin de réseau : l'ouvrir enverrait l'identité de la personne à une autre machine.
    Network,
    /// Ni PNG, ni JPEG, ni WebP, ou un fichier abîmé.
    NotAnImage,
    TooLarge,
}

impl ImageError {
    /// Clé de la phrase qui le dit, dans `trackstorm-i18n`.
    pub fn key(self) -> &'static str {
        match self {
            Self::NotFound => "image.not_found",
            Self::Unreadable => "image.unreadable",
            Self::Network => "image.network",
            Self::NotAnImage => "image.not_an_image",
            Self::TooLarge => "image.too_large",
        }
    }
}

/// Une image prête à être rangée.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Prepared {
    pub fn captioned(self, caption: impl Into<String>) -> NewImage {
        NewImage {
            caption: caption.into(),
            format: self.format,
            width: self.width.into(),
            height: self.height.into(),
            data: self.data.into(),
        }
    }
}

/// Lit, contrôle et réduit l'image de ce fichier.
pub fn load(path: &Path) -> Result<Prepared, ImageError> {
    if is_on_network(path) {
        return Err(ImageError::Network);
    }
    prepare(&read(path)?)
}

#[cfg(windows)]
fn is_on_network(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
}

#[cfg(not(windows))]
fn is_on_network(_: &Path) -> bool {
    false
}

fn read(path: &Path) -> Result<Vec<u8>, ImageError> {
    // Avant d'ouvrir : un tube nommé attendrait pour toujours.
    let found = std::fs::metadata(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::PermissionDenied => ImageError::Unreadable,
        _ => ImageError::NotFound,
    })?;
    if !found.is_file() {
        return Err(ImageError::NotFound);
    }
    let file = File::open(path).map_err(|_| ImageError::Unreadable)?;
    let mut bytes = Vec::new();
    let read = file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes);
    read.map_err(|_| ImageError::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImageError::TooLarge);
    }
    Ok(bytes)
}

/// La même chose, à partir du contenu d'un fichier.
pub fn prepare(bytes: &[u8]) -> Result<Prepared, ImageError> {
    let image = decode(bytes)?;
    let image = if image.width().max(image.height()) > MAX_SIDE {
        image.resize(MAX_SIDE, MAX_SIDE, FilterType::CatmullRom)
    } else {
        image
    };
    encode(on_white(&image))
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, ImageError> {
    let refused = |error| match error {
        image::ImageError::Limits(_) => ImageError::TooLarge,
        _ => ImageError::NotAnImage,
    };
    let format = image::guess_format(bytes).map_err(refused)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_READ_SIDE);
    limits.max_image_height = Some(MAX_READ_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(refused)?;
    let orientation = decoder.orientation();
    let orientation = orientation.unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(refused)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Une image transparente se lirait sur un thème et pas sur l'autre.
fn on_white(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let image = image.to_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, alpha] = image.get_pixel(x, y).0;
        let blend = |c: u8| {
            let (c, alpha) = (u32::from(c), u32::from(alpha));
            ((c * alpha + 255 * (255 - alpha) + 127) / 255) as u8
        };
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

fn encode(mut image: RgbImage) -> Result<Prepared, ImageError> {
    // Écrire en mémoire n'échoue pas pour une image RVB de cette taille.
    let failed = |_| ImageError::NotAnImage;
    let mut data = Vec::new();
    let color = ExtendedColorType::Rgb8;
    let written = PngEncoder::new(&mut data);
    let (width, height) = image.dimensions();
    let written = written.write_image(&image, width, height, color);
    written.map_err(failed)?;
    if data.len() <= MAX_PNG_BYTES {
        return Ok(Prepared {
            format: ImageFormat::Png,
            width,
            height,
            data,
        });
    }
    loop {
        let (width, height) = image.dimensions();
        for quality in JPEG_QUALITIES {
            data.clear();
            let encoder = JpegEncoder::new_with_quality(&mut data, quality);
            let written = encoder.write_image(&image, width, height, color);
            written.map_err(failed)?;
            if data.len() <= MAX_IMAGE_BYTES {
                return Ok(Prepared {
                    format: ImageFormat::Jpeg,
                    width,
                    height,
                    data,
                });
            }
        }
        let smaller = |side: u32| (side * 3 / 4).max(1);
        image = image::imageops::resize(
            &image,
            smaller(width),
            smaller(height),
            FilterType::CatmullRom,
        );
    }
}
