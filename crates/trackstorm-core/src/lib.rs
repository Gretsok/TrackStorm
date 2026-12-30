//! Le cœur de TrackStorm : l'état d'un projet, ses règles et ses commandes. Aucune entrée ni
//! sortie ; l'heure est toujours donnée par l'appelant.

mod check;
mod command;
mod event;
mod execute;
mod id;
mod model;
mod refusal;
mod repository;
mod view;

pub use command::*;
pub use event::*;
pub use execute::{
    ImageData, MAX_BATCH, MAX_CRITERIA, MAX_IMAGE_BYTES, MAX_IMAGES, MAX_OPTIONS, MAX_TAGS,
    Outcome, create_project, execute, normalize_tag,
};
pub use id::*;
pub use model::*;
pub use refusal::*;
pub use repository::{
    github_branch_page, github_repository, name_tells, normalize_repository, repository_label,
    suggested_branch,
};
pub use view::{Expected, InboxItem, Phase, fold};
