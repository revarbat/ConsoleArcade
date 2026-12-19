//! One folder per game. To add a game: make games/<id>/mod.rs with a `pub const INFO: Info`
//! and a type that implements `Game`, then list it here.
use crate::common::Info;

pub mod sentinel;
pub mod meteors;
pub mod burrow;
pub mod vortex;
pub mod armada;
pub mod swarm;
pub mod crypt;

pub const ALL: [&Info; 7] = [&sentinel::INFO, &meteors::INFO, &burrow::INFO, &vortex::INFO, &armada::INFO, &swarm::INFO, &crypt::INFO];
