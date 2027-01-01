//! Commandes appelées par l'interface. Elles ne touchent jamais au son directement :
//! elles lisent `Etat` et envoient des `Action` au moteur.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;

use serde::Serialize;
use tauri::State;

use crate::audio::buffers::Mesures;
use crate::audio::sounds::EXTENSIONS;
use crate::engine::{Action, Connexion, Partage};
use crate::voicemeeter::Routage;

pub struct Pont {
    dossier: PathBuf,
    partage: Partage,
    mesures: Arc<Mesures>,
    actions: Sender<Action>,
    voicemeeter: Sender<()>,
    dialogue_ouvert: AtomicBool,
}

impl Pont {
    pub fn new(
        dossier: PathBuf,
        partage: Partage,
        mesures: Arc<Mesures>,
        actions: Sender<Action>,
        voicemeeter: Sender<()>,
    ) -> Self {
        Self {
            dossier,
            partage,
            mesures,
            actions,
            voicemeeter,
            dialogue_ouvert: AtomicBool::new(false),
        }
    }

    fn envoyer(&self, action: Action) {
        // Échec impossible tant que le moteur tourne.
        let _ = self.actions.send(action);
    }
}

#[derive(Serialize)]
pub struct VueMicro {
    id: String,
    nom: String,
}

#[derive(Serialize)]
pub struct VueSon {
    nom: String,
    fichier: String,
    volume: f32,
    secondes: f64,
}

/// Ce qui change rarement. Relu par l'interface quand `revision` change.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueEtat {
    revision: u64,
    connexion: &'static str,
    panne: Option<String>,
    voix: bool,
    micros: Vec<VueMicro>,
    micro: Option<String>,
    cable: Option<String>,
    routage: &'static str,
    /// Réglages à faire par l'utilisateur pour être entendu.
    etapes: &'static [&'static str],
    casque: Option<String>,
    casque_erreur: Option<String>,
    sons: Vec<VueSon>,
    chargement: bool,
    erreurs: Vec<String>,
    raccourcis_pris: Vec<usize>,
    dossier: String,
    formats: &'static [&'static str],
}

/// Ce qui bouge en permanence, lu plusieurs fois par seconde.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueDirect {
    revision: u64,
    /// Plus fort niveau du micro depuis la dernière lecture, de 0 à 1.
    niveau: f32,
    /// Avancement de chaque son, de 0 à 1, ou `null` s'il est arrêté.
    lectures: Vec<Option<f32>>,
    coupures: u64,
    sauts: u64,
    pertes: u64,
    reserve_ms: u32,
}

#[tauri::command]
pub fn etat(pont: State<Pont>) -> VueEtat {
    let etat = pont.partage.lire();
    let (connexion, panne) = match etat.connexion {
        Connexion::EnCours => ("enCours", None),
        Connexion::Active => ("active", None),
        Connexion::CableAbsent => ("cableAbsent", None),
        Connexion::Panne(raison) => ("panne", Some(raison)),
    };
    let (casque, casque_erreur) = match etat.casque {
        Ok(nom) => (Some(nom).filter(|n| !n.is_empty()), None),
        Err(e) => (None, Some(e)),
    };
    VueEtat {
        revision: etat.revision,
        connexion,
        panne,
        voix: etat.voix,
        micros: etat
            .micros
            .into_iter()
            .map(|m| VueMicro {
                id: m.id.to_string(),
                nom: m.nom,
            })
            .collect(),
        micro: etat.micro.map(|id| id.to_string()),
        etapes: etat.cable.as_ref().map_or(&[], |c| {
            if etat.voix {
                c.etapes.avec_voix
            } else {
                c.etapes.sons_seuls
            }
        }),
        cable: etat.cable.map(|c| c.nom),
        routage: match etat.routage {
            Routage::Inconnu => "inconnu",
            Routage::Ferme => "ferme",
            Routage::Muet => "muet",
            Routage::Double => "double",
            Routage::Bon => "bon",
        },
        casque,
        casque_erreur,
        sons: etat
            .sons
            .iter()
            .map(|s| VueSon {
                nom: s.nom.clone(),
                fichier: s.fichier.clone(),
                volume: s.volume(),
                secondes: s.secondes(),
            })
            .collect(),
        chargement: etat.chargement,
        erreurs: etat.erreurs,
        raccourcis_pris: etat.raccourcis_pris,
        dossier: pont.dossier.display().to_string(),
        formats: &EXTENSIONS,
    }
}

#[tauri::command]
pub fn direct(pont: State<Pont>) -> VueDirect {
    let (revision, sons) = pont.partage.sons();
    let m = &pont.mesures;
    VueDirect {
        revision,
        niveau: m.prendre_cretes().0,
        lectures: sons.iter().map(|s| s.progression()).collect(),
        coupures: m.coupures.load(Relaxed),
        sauts: m.sauts.load(Relaxed),
        pertes: m.pertes_systeme.load(Relaxed),
        reserve_ms: m.reserve_us.load(Relaxed) / 1000,
    }
}

#[tauri::command]
pub fn jouer(pont: State<Pont>, son: usize) {
    pont.envoyer(Action::Jouer(son));
}

#[tauri::command]
pub fn tout_arreter(pont: State<Pont>) {
    pont.envoyer(Action::ToutArreter);
}

/// Volume pour les autres. `valeur` : de 0 à 1.
#[tauri::command]
pub fn volume(pont: State<Pont>, valeur: f32) {
    if valeur.is_finite() {
        pont.envoyer(Action::Volume(valeur.clamp(0.0, 1.0)));
    }
}

/// Volume dans le casque de l'utilisateur. `valeur` : de 0 à 1.
#[tauri::command]
pub fn volume_casque(pont: State<Pont>, valeur: f32) {
    if valeur.is_finite() {
        pont.envoyer(Action::VolumeCasque(valeur.clamp(0.0, 1.0)));
    }
}

/// `valeur` : 1 pour le volume d'origine.
#[tauri::command]
pub fn volume_son(pont: State<Pont>, fichier: String, valeur: f32) {
    if valeur.is_finite() {
        pont.envoyer(Action::VolumeSon(fichier, valeur));
    }
}

#[tauri::command]
pub fn placer(pont: State<Pont>, fichier: String, rang: usize) {
    pont.envoyer(Action::Placer(fichier, rang));
}

#[tauri::command]
pub fn supprimer(pont: State<Pont>, fichier: String) {
    pont.envoyer(Action::Supprimer(fichier));
}

/// Envoyer aussi le micro, ou seulement les sons.
#[tauri::command]
pub fn voix(pont: State<Pont>, active: bool) {
    pont.envoyer(Action::Voix(active));
}

#[tauri::command]
pub fn choisir_micro(pont: State<Pont>, id: String) -> Result<(), String> {
    let id = id
        .parse()
        .map_err(|_| "identifiant de micro invalide".to_string())?;
    pont.envoyer(Action::ChoisirMicro(id));
    Ok(())
}

/// Corrige les réglages de Voicemeeter, sur un clic de l'utilisateur.
#[tauri::command]
pub fn regler_voicemeeter(pont: State<Pont>) {
    let _ = pont.voicemeeter.send(());
}

#[tauri::command]
pub fn recharger(pont: State<Pont>) {
    pont.envoyer(Action::Recharger);
}

/// Fichiers déposés sur la fenêtre.
#[tauri::command]
pub fn importer(pont: State<Pont>, fichiers: Vec<PathBuf>) {
    pont.envoyer(Action::Importer(fichiers));
}

/// Ouvre le choix de fichiers. `async` : hors du thread de la fenêtre, qui se figerait.
#[tauri::command(async)]
pub fn ajouter(pont: State<Pont>) {
    if pont.dialogue_ouvert.swap(true, Relaxed) {
        return;
    }
    let fichiers = rfd::FileDialog::new()
        .set_title("Ajouter des sons")
        .add_filter("Fichiers audio", &EXTENSIONS)
        .pick_files();
    pont.dialogue_ouvert.store(false, Relaxed);
    if let Some(fichiers) = fichiers {
        pont.envoyer(Action::Importer(fichiers));
    }
}

#[tauri::command]
pub fn ouvrir_dossier(pont: State<Pont>) -> Result<(), String> {
    Command::new("explorer")
        .arg(&pont.dossier)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir le dossier : {e}"))
}
