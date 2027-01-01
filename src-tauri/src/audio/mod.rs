//! Tout ce qui touche au son : périphériques, flux et buffers.

pub mod buffers;
pub mod devices;
pub mod mixer;
pub mod sounds;
pub mod streams;

/// Fréquence interne de l'application : tout le traitement se fait en mono, f32, 48 kHz.
pub const FREQUENCE_INTERNE: u32 = 48_000;
