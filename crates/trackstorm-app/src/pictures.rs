//! Les captures affichées. Demandées au fil des projets quand on les voit pour la première fois,
//! gardées tant qu'elles servent.

use crate::snapshot::Slot;
use egui::{Context, TextureHandle, TextureOptions};
use std::{collections::HashMap, sync::Arc};

/// Plus grand côté, en pixels : une vignette n'a pas besoin d'un écran entier en mémoire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detail {
    Thumb,
    Card,
    Full,
}

impl Detail {
    pub fn max_side(self) -> u32 {
        match self {
            Self::Thumb => 96,
            Self::Card => 960,
            Self::Full => 4_096,
        }
    }

    /// Au-delà, la moins récemment vue est oubliée.
    fn budget(self) -> usize {
        match self {
            Self::Thumb => 600,
            Self::Card => 48,
            Self::Full => 2,
        }
    }
}

pub type Key = (Slot, i64, Detail);

enum Picture {
    Asked,
    Missing,
    Ready(TextureHandle),
}

pub enum Shown {
    Waiting,
    Missing,
    Ready(TextureHandle),
}

#[derive(Default)]
pub struct Pictures {
    known: HashMap<Key, (Picture, u64)>,
    pub wanted: Vec<Key>,
}

impl Pictures {
    pub fn get(&mut self, ctx: &Context, key: Key) -> Shown {
        let pass = ctx.cumulative_pass_nr();
        let wanted = &mut self.wanted;
        let (picture, seen) = self.known.entry(key).or_insert_with(|| {
            wanted.push(key);
            (Picture::Asked, pass)
        });
        *seen = pass;
        match picture {
            Picture::Asked => Shown::Waiting,
            Picture::Missing => Shown::Missing,
            Picture::Ready(texture) => Shown::Ready(texture.clone()),
        }
    }

    pub fn arrived(&mut self, ctx: &Context, key: Key, image: Option<Arc<egui::ColorImage>>) {
        let pass = ctx.cumulative_pass_nr();
        let picture = match image {
            None => Picture::Missing,
            Some(image) => {
                let name = format!("{key:?}");
                Picture::Ready(ctx.load_texture(name, image, TextureOptions::LINEAR))
            }
        };
        self.known.insert(key, (picture, pass));
        self.forget_oldest(key.2);
    }

    pub fn is_waiting(&self) -> bool {
        let mut pictures = self.known.values();
        pictures.any(|(picture, _)| matches!(picture, Picture::Asked))
    }

    fn forget_oldest(&mut self, detail: Detail) {
        let mut same: Vec<_> = self.known.iter().filter(|(k, _)| k.2 == detail).collect();
        if same.len() <= detail.budget() {
            return;
        }
        same.sort_by_key(|(_, (_, seen))| *seen);
        let extra = same.len() - detail.budget();
        let old: Vec<_> = same.into_iter().take(extra).map(|(k, _)| *k).collect();
        for key in old {
            self.known.remove(&key);
        }
    }

    /// Une capture retirée ne doit pas survivre à l'écran ; un projet rouvert se redemande.
    pub fn forget(&mut self, slot: Slot) {
        self.known.retain(|key, _| key.0 != slot);
    }
}
