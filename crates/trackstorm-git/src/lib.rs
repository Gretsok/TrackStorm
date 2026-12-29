//! Ce que TrackStorm lit de Git et de GitHub. Il n'y écrit jamais : ni branche, ni commit, ni
//! demande de fusion. Ce sont les agents qui travaillent dans le dépôt.

mod folder;
mod github;

pub use folder::repository_of;
pub use github::{
    Access, BranchState, Branches, INSTALL_PAGE, LOGIN, PullRequest, PullState, branches,
};
