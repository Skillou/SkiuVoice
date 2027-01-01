//! Ordre et volume de chaque son, gardés dans le dossier des sons d'un lancement à l'autre.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audio::sounds::Son;

const FICHIER: &str = "reglages.json";
/// 1 : volume d'origine. Au-delà, le son est amplifié.
pub const VOLUME_SON_MAX: f32 = 2.0;

#[derive(Serialize, Deserialize)]
struct ReglageSon {
    fichier: String,
    volume: f32,
}

/// Dans l'ordre des pads. Un fichier devenu illisible garde sa ligne.
#[derive(Default, Serialize, Deserialize)]
pub struct Reglages {
    sons: Vec<ReglageSon>,
}

impl Reglages {
    pub fn lire(dossier: &Path) -> Result<Self, String> {
        let texte = match std::fs::read_to_string(dossier.join(FICHIER)) {
            Ok(texte) => texte,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("{FICHIER} : lecture impossible ({e})")),
        };
        serde_json::from_str(&texte)
            .map_err(|e| format!("{FICHIER} : contenu invalide, ordre et volumes oubliés ({e})"))
    }

    pub fn ecrire(&self, dossier: &Path) -> io::Result<()> {
        // Passe par un second fichier : une coupure ne laisse jamais un fichier à moitié écrit.
        let provisoire = dossier.join(format!("{FICHIER}.tmp"));
        std::fs::write(&provisoire, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(provisoire, dossier.join(FICHIER))
    }

    /// Remet les sons dans l'ordre choisi, avec leur volume. Les nouveaux vont à la fin,
    /// pour ne pas décaler les raccourcis des autres.
    pub fn appliquer(&mut self, sons: &mut [Son]) {
        for son in sons.iter() {
            if self.position(&son.fichier).is_none() {
                self.sons.push(ReglageSon {
                    fichier: son.fichier.clone(),
                    volume: 1.0,
                });
            }
        }
        sons.sort_by_key(|son| self.position(&son.fichier));
        for son in sons.iter() {
            if let Some(i) = self.position(&son.fichier) {
                son.definir_volume(self.sons[i].volume.clamp(0.0, VOLUME_SON_MAX));
            }
        }
    }

    pub fn definir_volume(&mut self, fichier: &str, volume: f32) {
        if let Some(i) = self.position(fichier) {
            self.sons[i].volume = volume;
        }
    }

    pub fn echanger(&mut self, a: &str, b: &str) {
        if let (Some(a), Some(b)) = (self.position(a), self.position(b)) {
            self.sons.swap(a, b);
        }
    }

    pub fn oublier(&mut self, fichier: &str) {
        self.sons.retain(|s| s.fichier != fichier);
    }

    fn position(&self, fichier: &str) -> Option<usize> {
        self.sons.iter().position(|s| s.fichier == fichier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sons(fichiers: &[&str]) -> Vec<Son> {
        fichiers
            .iter()
            .map(|f| Son::new((*f).to_string(), f.to_string(), vec![0.0]))
            .collect()
    }

    fn noms(sons: &[Son]) -> Vec<&str> {
        sons.iter().map(|s| s.fichier.as_str()).collect()
    }

    #[test]
    fn garde_l_ordre_et_les_volumes_et_met_les_nouveaux_a_la_fin() {
        let dossier = std::env::temp_dir().join(format!("skiu-voice-regl-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let mut reglages = Reglages::lire(&dossier).unwrap();
        reglages.appliquer(&mut sons(&["b", "c", "d"]));
        reglages.echanger("b", "d");
        reglages.definir_volume("c", 1.5);
        reglages.ecrire(&dossier).unwrap();
        let relus = Reglages::lire(&dossier);
        std::fs::write(dossier.join(FICHIER), "{").unwrap();
        let casse = Reglages::lire(&dossier);
        std::fs::remove_dir_all(&dossier).unwrap();

        let mut relus = relus.unwrap();
        assert!(casse.is_err());
        let mut liste = sons(&["a", "b", "c", "d"]);
        relus.appliquer(&mut liste);
        assert_eq!(noms(&liste), ["d", "c", "b", "a"]);
        assert_eq!(liste[1].volume(), 1.5);

        relus.oublier("d");
        relus.appliquer(&mut liste);
        assert_eq!(noms(&liste), ["c", "b", "a", "d"]);
    }
}
