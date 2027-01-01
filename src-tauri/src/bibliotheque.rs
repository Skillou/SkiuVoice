//! Liste des sons : où se trouve chaque fichier, et ses réglages.
//!
//! Les fichiers audio ne sont jamais copiés, déplacés ni supprimés : seule cette liste
//! est enregistrée, dans les données de l'application.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::audio::sounds;

const FICHIER: &str = "sons.json";
const FICHIER_ABIME: &str = "sons.abime.json";
/// 1 : volume d'origine. Au-delà, le son est amplifié.
const VOLUME_SON_MAX: f32 = 2.0;
const NOM_MAX: usize = 80;

/// Ce que l'utilisateur règle pour un son.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglage {
    /// Nom choisi, sinon celui du fichier.
    pub nom: Option<String>,
    pub volume: f32,
    pub boucle: bool,
    pub favori: bool,
    /// Rang dans la palette de l'interface, sinon selon la place du pad.
    pub couleur: Option<u8>,
    /// Partie jouée, en secondes.
    pub debut: f64,
    pub fin: Option<f64>,
}

impl Default for Reglage {
    fn default() -> Self {
        Self {
            nom: None,
            volume: 1.0,
            boucle: false,
            favori: false,
            couleur: None,
            debut: 0.0,
            fin: None,
        }
    }
}

impl Reglage {
    fn assainir(mut self) -> Self {
        self.nom = self
            .nom
            .map(|n| n.trim().chars().take(NOM_MAX).collect::<String>())
            .filter(|n| !n.is_empty());
        self.volume = self.volume.clamp(0.0, VOLUME_SON_MAX);
        self.debut = self.debut.max(0.0);
        self.fin = self.fin.filter(|f| *f > self.debut);
        self
    }
}

/// Raccourci clavier global choisi pour un son.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raccourci {
    pub ctrl: bool,
    pub alt: bool,
    pub maj: bool,
    /// Code de touche virtuelle de Windows.
    pub touche: u32,
    /// Nom de la touche, pour l'affichage.
    pub nom: String,
}

impl Raccourci {
    /// Refuse ce qui gênerait la frappe ou Windows.
    pub fn verifier(&self) -> Result<(), &'static str> {
        const F4: u32 = 0x73;
        let chiffre = (0x30..=0x39).contains(&self.touche);
        let fonction = (0x70..=0x87).contains(&self.touche);
        let pave = (0x60..=0x6F).contains(&self.touche);
        if !(0x08..=0xFE).contains(&self.touche) || (0x10..=0x12).contains(&self.touche) {
            return Err("touche non prise en charge");
        }
        if self.ctrl && self.alt {
            return Err("Ctrl + Alt correspond à AltGr, qui sert à taper @ ou #");
        }
        if self.alt && !self.maj && (chiffre || self.touche == F4) {
            return Err("ce raccourci est déjà réservé");
        }
        if !(self.ctrl || self.alt || fonction || pave) {
            return Err("ajoute Ctrl ou Alt, ou prends une touche F1 à F24 ou du pavé numérique");
        }
        Ok(())
    }

    fn meme_combinaison(&self, autre: &Self) -> bool {
        (self.ctrl, self.alt, self.maj, self.touche)
            == (autre.ctrl, autre.alt, autre.maj, autre.touche)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fiche {
    /// Chemin complet : identifie le son.
    pub fichier: String,
    #[serde(flatten)]
    pub reglage: Reglage,
    #[serde(default)]
    pub raccourci: Option<Raccourci>,
}

impl Fiche {
    pub fn new(fichier: String) -> Self {
        Self {
            fichier,
            reglage: Reglage::default(),
            raccourci: None,
        }
    }
}

/// Dans l'ordre des pads. Un fichier momentanément illisible garde sa fiche.
#[derive(Default, Serialize, Deserialize)]
pub struct Bibliotheque {
    pub sons: Vec<Fiche>,
}

impl Bibliotheque {
    /// `Ok(None)` : aucune liste n'a encore été enregistrée.
    pub fn lire(dossier: &Path) -> Result<Option<Self>, String> {
        let chemin = dossier.join(FICHIER);
        let texte = match std::fs::read_to_string(&chemin) {
            Ok(texte) => texte,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("liste des sons illisible ({e})")),
        };
        serde_json::from_str(&texte).map(Some).map_err(|e| {
            // Mise de côté : le prochain enregistrement ne doit pas l'effacer.
            let _ = std::fs::rename(&chemin, dossier.join(FICHIER_ABIME));
            format!("liste des sons abîmée, gardée sous le nom {FICHIER_ABIME} ({e})")
        })
    }

    pub fn ecrire(&self, dossier: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dossier)?;
        // Passe par un second fichier : une coupure ne laisse jamais un fichier à moitié écrit.
        let provisoire = dossier.join(format!("{FICHIER}.tmp"));
        std::fs::write(&provisoire, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(provisoire, dossier.join(FICHIER))
    }

    /// Reprend les sons des premières versions, qui les copiaient dans un dossier.
    /// Ils y restent : on retient seulement leur emplacement, leur ordre et leur volume.
    pub fn reprendre(ancien: &Path) -> Self {
        #[derive(Deserialize)]
        struct AncienSon {
            fichier: String,
            volume: f32,
        }
        #[derive(Deserialize)]
        struct AnciensReglages {
            sons: Vec<AncienSon>,
        }
        let anciens = std::fs::read(ancien.join("reglages.json"))
            .ok()
            .and_then(|t| serde_json::from_slice::<AnciensReglages>(&t).ok())
            .map_or_else(Vec::new, |r| r.sons);
        let rang = |f: &Path| {
            let nom = f.file_name().unwrap_or_default();
            anciens.iter().position(|a| nom == a.fichier.as_str())
        };
        let mut fichiers = sounds::lister(ancien);
        fichiers.sort_by_key(|f| rang(f).unwrap_or(usize::MAX));
        let sons = fichiers
            .iter()
            .filter_map(|f| {
                let mut fiche = Fiche::new(f.to_str()?.to_string());
                if let Some(i) = rang(f) {
                    fiche.reglage.volume = anciens[i].volume;
                    fiche.reglage = fiche.reglage.assainir();
                }
                Some(fiche)
            })
            .collect();
        Self { sons }
    }

    pub fn fiche(&self, fichier: &str) -> Option<&Fiche> {
        self.sons.iter().find(|f| f.fichier == fichier)
    }

    /// Windows ne distingue pas les majuscules dans les chemins.
    pub fn contient(&self, fichier: &str) -> bool {
        let cherche = fichier.to_lowercase();
        self.sons
            .iter()
            .any(|f| f.fichier.to_lowercase() == cherche)
    }

    pub fn regler(&mut self, fichier: &str, reglage: Reglage) {
        if let Some(fiche) = self.sons.iter_mut().find(|f| f.fichier == fichier) {
            fiche.reglage = reglage.assainir();
        }
    }

    /// Un raccourci ne sert qu'à un son : l'ancien propriétaire le perd.
    pub fn definir_raccourci(&mut self, fichier: &str, raccourci: Option<Raccourci>) {
        for fiche in &mut self.sons {
            if fiche.fichier == fichier {
                fiche.raccourci.clone_from(&raccourci);
            } else if let (Some(a), Some(b)) = (&fiche.raccourci, &raccourci)
                && a.meme_combinaison(b)
            {
                fiche.raccourci = None;
            }
        }
    }

    pub fn echanger(&mut self, a: &str, b: &str) {
        let rang = |f: &str| self.sons.iter().position(|s| s.fichier == f);
        if let (Some(a), Some(b)) = (rang(a), rang(b)) {
            self.sons.swap(a, b);
        }
    }

    pub fn retirer(&mut self, fichiers: &[String]) {
        self.sons.retain(|s| !fichiers.contains(&s.fichier));
    }
}

/// Le fichier a-t-il été supprimé, déplacé ou renommé ? Un disque débranché ne compte pas :
/// ses sons reviendront avec lui.
pub fn disparu(fichier: &Path) -> bool {
    let absent = std::fs::metadata(fichier).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    absent && fichier.ancestors().last().is_some_and(Path::exists)
}

/// Remplace chaque dossier déposé par les sons qu'il contient.
pub fn deplier(chemins: Vec<PathBuf>) -> Vec<PathBuf> {
    chemins
        .into_iter()
        .flat_map(|c| {
            if c.is_dir() {
                sounds::lister(&c)
            } else {
                vec![c]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skiu-voice-{nom}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touche(ctrl: bool, alt: bool, touche: u32) -> Raccourci {
        Raccourci {
            ctrl,
            alt,
            maj: false,
            touche,
            nom: String::new(),
        }
    }

    #[test]
    fn garde_l_ordre_et_les_reglages() {
        let d = dossier("biblio");
        let premiere = Bibliotheque::lire(&d).unwrap().is_none();
        let mut b = Bibliotheque {
            sons: ["a", "b", "c"].map(|f| Fiche::new(f.into())).into(),
        };
        b.echanger("a", "c");
        b.regler(
            "b",
            Reglage {
                nom: Some("  Bonjour ".into()),
                volume: 9.0,
                debut: 2.0,
                fin: Some(1.0),
                boucle: true,
                ..Reglage::default()
            },
        );
        b.definir_raccourci("a", Some(touche(true, false, 0x41)));
        b.definir_raccourci("b", Some(touche(true, false, 0x41)));
        b.ecrire(&d).unwrap();
        let relue = Bibliotheque::lire(&d);
        std::fs::write(d.join(FICHIER), "{").unwrap();
        let casse = Bibliotheque::lire(&d);
        let gardee = d.join(FICHIER_ABIME).exists();
        std::fs::remove_dir_all(&d).unwrap();

        assert!(premiere && gardee && casse.is_err());
        let relue = relue.unwrap().unwrap();
        assert_eq!(relue.sons, b.sons);
        let ordre: Vec<_> = relue.sons.iter().map(|f| f.fichier.as_str()).collect();
        assert_eq!(ordre, ["c", "b", "a"]);
        let r = &relue.sons[1].reglage;
        assert_eq!(
            (r.nom.as_deref(), r.volume, r.fin),
            (Some("Bonjour"), 2.0, None)
        );
        assert!(relue.sons[1].raccourci.is_some() && relue.sons[2].raccourci.is_none());
    }

    #[test]
    fn reprend_l_ancien_dossier_sans_y_toucher() {
        let d = dossier("ancien");
        for f in ["a.mp3", "b.mp3", "c.mp3", "notes.txt"] {
            std::fs::write(d.join(f), f).unwrap();
        }
        let json =
            r#"{"sons":[{"fichier":"c.mp3","volume":1.5},{"fichier":"a.mp3","volume":1.0}]}"#;
        std::fs::write(d.join("reglages.json"), json).unwrap();
        let b = Bibliotheque::reprendre(&d);
        let restants = std::fs::read_dir(&d).unwrap().count();
        let attendus = ["c.mp3", "a.mp3", "b.mp3"].map(|f| d.join(f).display().to_string());
        std::fs::remove_dir_all(&d).unwrap();

        let trouves: Vec<_> = b.sons.iter().map(|f| f.fichier.clone()).collect();
        assert_eq!(trouves, attendus);
        assert_eq!(b.sons[0].reglage.volume, 1.5);
        assert_eq!(restants, 5);
    }

    #[test]
    fn distingue_un_fichier_supprime_d_un_disque_debranche() {
        let d = dossier("disparu");
        let f = d.join("a.mp3");
        std::fs::write(&f, "a").unwrap();
        assert!(!disparu(&f));
        std::fs::remove_dir_all(&d).unwrap();
        assert!(disparu(&f));
        let libre = ('D'..='Z').find(|l| !Path::new(&format!("{l}:\\")).exists());
        if let Some(l) = libre {
            assert!(!disparu(Path::new(&format!("{l}:\\sons\\a.mp3"))));
        }
    }

    #[test]
    fn refuse_les_raccourcis_genants() {
        assert!(touche(true, false, 0x41).verifier().is_ok());
        assert!(touche(false, false, 0x74).verifier().is_ok());
        assert!(touche(false, false, 0x41).verifier().is_err());
        assert!(touche(true, true, 0x41).verifier().is_err());
        assert!(touche(false, true, 0x31).verifier().is_err());
        assert!(touche(true, false, 0x11).verifier().is_err());
    }
}
