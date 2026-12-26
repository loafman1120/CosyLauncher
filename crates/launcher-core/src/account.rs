//! Minecraft account authentication and saved profile management.
mod core;

pub use core::yggdrasil;
pub use core::{
    Account, AuthStage, DeviceLogin, LoginOutcome, LoginStore, Microsoft, ProfileId, SavedProfile,
};
