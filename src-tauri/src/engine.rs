//! Le moteur : ouvre les flux audio, les surveille et les rouvre en cas de problème.
//!
//! Il tourne dans son propre thread. L'interface lui envoie des `Action` et lit `Etat`.
//! Le verrou d'`Etat` n'est jamais pris par les callbacks audio.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cpal::{DeviceId, Host};

use crate::audio::buffers::Mesures;
use crate::audio::devices::{self, Cable, Micro};
use crate::audio::mixer::Ordre;
use crate::audio::sounds::{self, Banque, Son};
use crate::audio::streams::{self, Flux, Retour};
use crate::corbeille;
use crate::reglages::{Reglages, VOLUME_SON_MAX};
use crate::voicemeeter::Routage;

pub const VOLUME_DEPART: f32 = 0.5;
const PAUSE_RECONNEXION: Duration = Duration::from_secs(2);
/// Sans aucun son reçu ou demandé pendant ce délai, le flux est considéré comme bloqué.
const DELAI_BLOCAGE: Duration = Duration::from_secs(3);

pub enum Action {
    /// Joue un son à la place de celui en cours, ou l'arrête si c'est déjà lui.
    Jouer(usize),
    ToutArreter,
    /// Volume pour les autres (câble), de 0 à 1.
    Volume(f32),
    /// Volume pour l'utilisateur (casque), de 0 à 1.
    VolumeCasque(f32),
    /// Volume propre à un fichier, 1 étant celui d'origine.
    VolumeSon(String, f32),
    /// Échange un fichier avec celui qui occupe ce rang, et donc ce raccourci.
    Placer(String, usize),
    /// Met un fichier à la Corbeille.
    Supprimer(String),
    /// Envoyer aussi le micro dans le câble, en plus des sons.
    Voix(bool),
    ChoisirMicro(DeviceId),
    /// Copie des fichiers dans le dossier des sons, puis recharge.
    Importer(Vec<PathBuf>),
    Recharger,
    /// Raccourcis refusés par Windows (déjà pris par une autre application).
    RaccourcisPris(Vec<usize>),
}

#[derive(Clone, PartialEq)]
pub enum Connexion {
    EnCours,
    Active,
    CableAbsent,
    Panne(String),
}

/// Ce que l'interface affiche.
#[derive(Clone)]
pub struct Etat {
    /// Augmente à chaque modification.
    pub revision: u64,
    pub connexion: Connexion,
    /// Le micro est-il envoyé avec les sons ?
    pub voix: bool,
    pub micros: Vec<Micro>,
    pub micro: Option<DeviceId>,
    pub cable: Option<Cable>,
    pub routage: Routage,
    /// Nom de la sortie où l'utilisateur entend les sons, ou raison de son absence.
    pub casque: Result<String, String>,
    pub sons: Banque,
    pub chargement: bool,
    /// Fichiers refusés lors du dernier chargement.
    pub erreurs: Vec<String>,
    pub raccourcis_pris: Vec<usize>,
}

/// État partagé entre le moteur et l'interface.
#[derive(Clone)]
pub struct Partage(Arc<Mutex<Etat>>);

impl Partage {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Etat {
            revision: 1,
            connexion: Connexion::EnCours,
            voix: false,
            micros: Vec::new(),
            micro: None,
            cable: None,
            routage: Routage::Inconnu,
            casque: Ok(String::new()),
            sons: Banque::default(),
            chargement: true,
            erreurs: Vec::new(),
            raccourcis_pris: Vec::new(),
        })))
    }

    pub fn lire(&self) -> Etat {
        self.verrou().clone()
    }

    /// Révision et sons, sans copier le reste.
    pub fn sons(&self) -> (u64, Banque) {
        let etat = self.verrou();
        (etat.revision, Arc::clone(&etat.sons))
    }

    pub fn nom_cable(&self) -> Option<String> {
        self.verrou().cable.as_ref().map(|c| c.nom.clone())
    }

    pub fn definir_routage(&self, routage: Routage) {
        let mut etat = self.verrou();
        if etat.routage != routage {
            etat.routage = routage;
            etat.revision += 1;
        }
    }

    fn modifier(&self) -> MutexGuard<'_, Etat> {
        let mut etat = self.verrou();
        etat.revision += 1;
        etat
    }

    fn verrou(&self) -> MutexGuard<'_, Etat> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Pourquoi la surveillance s'est terminée.
enum Fin {
    Quitter,
    /// Le micro ou les sons ont changé : il faut rouvrir les flux tout de suite.
    Relancer,
    Panne(&'static str),
}

pub struct Moteur {
    hote: Host,
    dossier: PathBuf,
    partage: Partage,
    mesures: Arc<Mesures>,
    actions: Receiver<Action>,
    sons: Banque,
    reglages: Reglages,
    /// `reglages` a changé depuis le dernier enregistrement.
    a_enregistrer: bool,
    volume: f32,
    volume_casque: f32,
    /// Coupée par défaut : le micro n'est alors même pas ouvert.
    voix: bool,
    micro: Option<DeviceId>,
    cable: Option<Cable>,
}

impl Moteur {
    pub fn new(
        dossier: PathBuf,
        partage: Partage,
        mesures: Arc<Mesures>,
        actions: Receiver<Action>,
    ) -> Self {
        Self {
            hote: cpal::default_host(),
            dossier,
            partage,
            mesures,
            actions,
            sons: Banque::default(),
            reglages: Reglages::default(),
            a_enregistrer: false,
            volume: VOLUME_DEPART,
            volume_casque: VOLUME_DEPART,
            voix: false,
            micro: None,
            cable: None,
        }
    }

    /// Tourne jusqu'à la fermeture de l'interface.
    pub fn lancer(mut self) {
        let mut erreurs = Vec::new();
        match Reglages::lire(&self.dossier) {
            Ok(reglages) => self.reglages = reglages,
            Err(e) => erreurs.push(e),
        }
        self.charger(erreurs);
        loop {
            let fin = match self.connecter() {
                Ok(mut flux) => {
                    self.partage.modifier().connexion = Connexion::Active;
                    self.surveiller(&mut flux)
                }
                Err(connexion) => {
                    self.partage.modifier().connexion = connexion;
                    self.patienter()
                }
            };
            match fin {
                Fin::Quitter => return,
                Fin::Relancer => {}
                Fin::Panne(raison) => {
                    self.partage.modifier().connexion = Connexion::Panne(raison.to_string());
                    if matches!(self.patienter(), Fin::Quitter) {
                        return;
                    }
                }
            }
        }
    }

    fn connecter(&mut self) -> Result<Flux, Connexion> {
        self.actualiser_micros();
        if self.cable.is_none() {
            self.cable = devices::choisir_cable(&self.hote);
            self.partage.modifier().cable = self.cable.clone();
        }
        let cable = self.cable.as_ref().ok_or(Connexion::CableAbsent)?;
        let panne = |m: &str| Connexion::Panne(m.to_string());
        let sortie = devices::trouver_cable(&self.hote, &cable.id)
            .ok_or_else(|| panne("câble virtuel introuvable"))?;
        let micro = if self.voix {
            let id = self
                .micro
                .as_ref()
                .ok_or_else(|| panne("aucun micro trouvé, branche-en un"))?;
            let micro = devices::trouver_micro(&self.hote, id)
                .ok_or_else(|| panne("micro introuvable, rebranche-le ou choisis-en un autre"))?;
            Some(micro)
        } else {
            None
        };
        streams::demarrer(
            micro.as_ref(),
            &sortie,
            &self.mesures,
            &self.sons,
            self.volume,
        )
        .map_err(Connexion::Panne)
    }

    /// Met à jour la liste, et choisit un micro si aucun ne l'a encore été.
    fn actualiser_micros(&mut self) {
        let Ok(micros) = devices::lister_micros(&self.hote) else {
            return;
        };
        if self.micro.is_none() {
            self.micro = micros
                .iter()
                .find(|m| m.par_defaut)
                .or(micros.first())
                .map(|m| m.id.clone());
        }
        let mut etat = self.partage.modifier();
        etat.micros = micros;
        etat.micro = self.micro.clone();
    }

    /// (Re)charge les sons du dossier. `erreurs` : messages à afficher en plus.
    fn charger(&mut self, mut erreurs: Vec<String>) {
        self.partage.modifier().chargement = true;
        match sounds::charger_dossier(&self.dossier) {
            Ok((mut sons, refuses)) => {
                self.reglages.appliquer(&mut sons);
                self.a_enregistrer = true;
                self.sons = Arc::new(sons.into_iter().map(Arc::new).collect());
                erreurs.extend(refuses);
            }
            Err(e) => erreurs.push(format!("dossier des sons illisible ({e})")),
        }
        let mut etat = self.partage.modifier();
        etat.sons = Arc::clone(&self.sons);
        etat.erreurs = erreurs;
        etat.chargement = false;
    }

    /// Change la liste sans relire les fichiers.
    fn remplacer_sons(&mut self, sons: Vec<Arc<Son>>) {
        self.sons = Arc::new(sons);
        self.a_enregistrer = true;
        self.partage.modifier().sons = Arc::clone(&self.sons);
    }

    fn rang(&self, fichier: &str) -> Option<usize> {
        self.sons.iter().position(|s| s.fichier == fichier)
    }

    /// Appelé quand plus aucune action n'arrive, pour ne pas écrire à chaque cran d'un curseur.
    fn enregistrer(&mut self) {
        if !self.a_enregistrer {
            return;
        }
        self.a_enregistrer = false;
        if let Err(e) = self.reglages.ecrire(&self.dossier) {
            let message = format!("ordre et volumes non enregistrés ({e})");
            let mut etat = self.partage.modifier();
            if !etat.erreurs.contains(&message) {
                etat.erreurs.push(message);
            }
        }
    }

    /// Traite une action. Renvoie `Some` s'il faut rouvrir les flux.
    fn traiter(&mut self, action: Action, flux: Option<(&mut Flux, &mut Casque)>) -> Option<Fin> {
        let ordre = match action {
            // Décidé ici pour que le câble et le casque reçoivent toujours le même ordre.
            Action::Jouer(i) => match self.sons.get(i) {
                Some(son) if son.progression().is_some() => Ordre::ToutArreter,
                _ => Ordre::Jouer(i),
            },
            Action::ToutArreter => Ordre::ToutArreter,
            Action::Volume(v) => {
                self.volume = v;
                if let Some((flux, _)) = flux {
                    flux.ordonner(Ordre::Volume(v));
                }
                return None;
            }
            Action::VolumeCasque(v) => {
                self.volume_casque = v;
                if let Some(retour) = flux.and_then(|(_, casque)| casque.retour.as_mut()) {
                    retour.ordonner(Ordre::Volume(v));
                }
                return None;
            }
            Action::VolumeSon(fichier, volume) => {
                let volume = volume.clamp(0.0, VOLUME_SON_MAX);
                if let Some(i) = self.rang(&fichier) {
                    self.sons[i].definir_volume(volume);
                    self.reglages.definir_volume(&fichier, volume);
                    self.a_enregistrer = true;
                    self.partage.modifier().sons = Arc::clone(&self.sons);
                }
                return None;
            }
            Action::Placer(fichier, rang) => {
                let origine = self.rang(&fichier)?;
                let occupant = self.sons.get(rang)?.fichier.clone();
                self.reglages.echanger(&fichier, &occupant);
                let mut sons = self.sons.to_vec();
                sons.swap(origine, rang);
                self.remplacer_sons(sons);
                return Some(Fin::Relancer);
            }
            Action::Supprimer(fichier) => {
                // Seul un son de la liste peut être supprimé.
                let rang = self.rang(&fichier)?;
                if let Err(e) = corbeille::jeter(&self.dossier.join(&fichier)) {
                    let mut etat = self.partage.modifier();
                    etat.erreurs.push(format!("{fichier} : {e}"));
                    return None;
                }
                self.reglages.oublier(&fichier);
                let mut sons = self.sons.to_vec();
                sons.remove(rang);
                self.remplacer_sons(sons);
                return Some(Fin::Relancer);
            }
            Action::Voix(active) => {
                if self.voix == active {
                    return None;
                }
                self.voix = active;
                self.partage.modifier().voix = active;
                return Some(Fin::Relancer);
            }
            Action::ChoisirMicro(id) => {
                self.micro = Some(id.clone());
                self.partage.modifier().micro = Some(id);
                return self.voix.then_some(Fin::Relancer);
            }
            Action::Importer(fichiers) => {
                let erreurs = importer(&fichiers, &self.dossier);
                self.charger(erreurs);
                return Some(Fin::Relancer);
            }
            Action::Recharger => {
                self.charger(Vec::new());
                return Some(Fin::Relancer);
            }
            Action::RaccourcisPris(liste) => {
                self.partage.modifier().raccourcis_pris = liste;
                return None;
            }
        };
        if let Some((flux, casque)) = flux {
            flux.ordonner(ordre);
            if let Some(retour) = &mut casque.retour {
                retour.ordonner(ordre);
            }
        }
        None
    }

    /// Attend avant une reconnexion, sans ignorer l'utilisateur.
    fn patienter(&mut self) -> Fin {
        let fin = Instant::now() + PAUSE_RECONNEXION;
        loop {
            match self
                .actions
                .recv_timeout(fin.saturating_duration_since(Instant::now()))
            {
                Ok(action) => {
                    if let Some(fin) = self.traiter(action, None) {
                        return fin;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.enregistrer();
                    return Fin::Relancer;
                }
                Err(RecvTimeoutError::Disconnected) => return Fin::Quitter,
            }
        }
    }

    fn surveiller(&mut self, flux: &mut Flux) -> Fin {
        let mut casque = Casque::default();
        let mut dernier_controle = Instant::now();
        let mut appels = (u64::MAX, u64::MAX);

        loop {
            self.entretenir_casque(&mut casque);
            match self.actions.recv_timeout(Duration::from_millis(200)) {
                Ok(action) => {
                    if let Some(fin) = self.traiter(action, Some((flux, &mut casque))) {
                        return fin;
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.enregistrer(),
                Err(RecvTimeoutError::Disconnected) => return Fin::Quitter,
            }
            if let Some(raison) = flux.panne() {
                return Fin::Panne(raison);
            }
            if dernier_controle.elapsed() >= DELAI_BLOCAGE {
                let actuels = (
                    self.mesures.appels_entree.load(Relaxed),
                    self.mesures.appels_sortie.load(Relaxed),
                );
                if self.voix && actuels.0 == appels.0 {
                    return Fin::Panne("le micro n'envoie plus de son");
                }
                if actuels.1 == appels.1 {
                    return Fin::Panne("le câble virtuel ne répond plus");
                }
                appels = actuels;
                // Pour voir apparaître un micro branché entre-temps.
                self.actualiser_micros();
                dernier_controle = Instant::now();
            }
        }
    }

    /// Ouvre ou rouvre le retour casque. Son absence ne coupe jamais le câble.
    fn entretenir_casque(&self, casque: &mut Casque) {
        if casque.retour.as_ref().is_some_and(Retour::en_panne) {
            casque.retour = None;
        }
        let trop_tot = casque
            .dernier_essai
            .is_some_and(|t| t.elapsed() < PAUSE_RECONNEXION);
        let Some(cable) = self.cable.as_ref() else {
            return;
        };
        if casque.retour.is_some() || trop_tot {
            return;
        }
        casque.dernier_essai = Some(Instant::now());
        let resultat =
            streams::demarrer_retour(&self.hote, &cable.id, &self.sons, self.volume_casque);
        self.partage.modifier().casque = match resultat {
            Ok(retour) => {
                let nom = retour.nom.clone();
                casque.retour = Some(retour);
                Ok(nom)
            }
            Err(e) => Err(e),
        };
    }
}

#[derive(Default)]
struct Casque {
    retour: Option<Retour>,
    dernier_essai: Option<Instant>,
}

/// Copie des fichiers dans le dossier des sons, sans jamais en écraser un.
/// Renvoie les messages d'erreur.
fn importer(fichiers: &[PathBuf], dossier: &Path) -> Vec<String> {
    fichiers
        .iter()
        .filter_map(|source| {
            let nom = source.file_name()?;
            let raison = if !sounds::extension_connue(source) {
                format!(
                    "format non pris en charge (acceptés : {})",
                    sounds::EXTENSIONS.join(", ")
                )
            } else {
                match copier_sans_ecraser(source, &dossier.join(nom)) {
                    Ok(()) => return None,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        "un son porte déjà ce nom".to_string()
                    }
                    Err(e) => format!("copie impossible ({e})"),
                }
            };
            Some(format!("{} : {raison}", nom.to_string_lossy()))
        })
        .collect()
}

fn copier_sans_ecraser(source: &Path, cible: &Path) -> std::io::Result<()> {
    let mut lecture = std::fs::File::open(source)?;
    let mut ecriture = std::fs::File::create_new(cible)?;
    let resultat = std::io::copy(&mut lecture, &mut ecriture);
    if resultat.is_err() {
        // Copie incomplète, créée à l'instant par nous.
        drop(ecriture);
        let _ = std::fs::remove_file(cible);
    }
    resultat.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importe_sans_ecraser() {
        let base = std::env::temp_dir().join(format!("skiu-voice-import-{}", std::process::id()));
        let dossier = base.join("sons");
        std::fs::create_dir_all(&dossier).unwrap();
        for (nom, contenu) in [("a.mp3", "nouveau"), ("b.mp3", "b"), ("c.txt", "c")] {
            std::fs::write(base.join(nom), contenu).unwrap();
        }
        std::fs::write(dossier.join("a.mp3"), "ancien").unwrap();

        let fichiers = ["a.mp3", "b.mp3", "c.txt"].map(|n| base.join(n));
        let erreurs = importer(&fichiers, &dossier);
        let ancien = std::fs::read_to_string(dossier.join("a.mp3")).unwrap();
        let copie = std::fs::read_to_string(dossier.join("b.mp3")).unwrap();
        let refuse = dossier.join("c.txt").exists();
        std::fs::remove_dir_all(&base).unwrap();

        assert_eq!((ancien.as_str(), copie.as_str()), ("ancien", "b"));
        assert!(!refuse);
        assert_eq!(erreurs.len(), 2, "{erreurs:?}");
    }
}
