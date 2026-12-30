//! Moteur de jeu : aucune entrée/sortie, aucun affichage, aucun son.
//!
//! Tout ce qui décide d'un score vit ici, pour être testable et rejouable à l'identique.
//! Les temps sont des entiers en microsecondes ([`Us`]) sur l'horloge du morceau.

pub mod compose;
pub mod import;
pub mod judge;
pub mod keys;
pub mod midi;
pub mod notation;
pub mod replay;
pub mod song;
pub mod sync;

/// Temps du morceau, en microsecondes.
pub type Us = i64;
