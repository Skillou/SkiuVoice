//! Le moteur : ouvre les flux audio, les surveille et les rouvre en cas de problème.
//!
//! Il tourne dans son propre thread. L'interface lui envoie des `Action` et lit `Etat`.
//! Le verrou d'`Etat` n'est jamais pris par les callbacks audio.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cpal::{DeviceId, Host};

use crate::audio::buffers::Mesures;
use crate::audio::devices::{self, Cable, Micro};
use crate::audio::mixer::Ordre;
use crate::audio::sounds::{self, Banque, Son};
use crate::audio::streams::{self, Flux, Retour};
use crate::bibliotheque::{self, Bibliotheque, Fiche, Raccourci, Reglage};
use crate::controls::Clavier;
use crate::voicemeeter::Routage;

pub const VOLUME_DEPART: f32 = 0.5;
const PAUSE_RECONNEXION: Duration = Duration::from_secs(2);
const PERIODE_FICHIERS: Duration = Duration::from_millis(1500);
/// Sans aucun son reçu ou demandé pendant ce délai, le flux est considéré comme bloqué.
const DELAI_BLOCAGE: Duration = Duration::from_secs(3);

pub enum Action {
    /// Joue un son, ou l'arrête s'il est déjà en cours.
    Jouer(usize),
    JouerFichier(String),
    /// Joue un son dans le casque seulement.
    Ecouter(String),
    ToutArreter,
    /// Met en pause ou reprend les sons en cours.
    Pause,
    /// Laisser plusieurs sons jouer ensemble.
    Superposer(bool),
    /// Donner à tous les sons une force comparable.
    Egaliser(bool),
    /// Volume pour les autres (câble), de 0 à 1.
    Volume(f32),
    /// Volume pour l'utilisateur (casque), de 0 à 1.
    VolumeCasque(f32),
    Regler(String, Reglage),
    DefinirRaccourci(String, Option<Raccourci>),
    /// Échange un fichier avec celui qui occupe ce rang, et donc ce raccourci.
    Placer(String, usize),
    /// Enlève un son de la liste. Le fichier n'est pas touché.
    Retirer(String),
    /// Fichiers qui semblent avoir été supprimés du disque.
    Disparus(Vec<String>),
    /// Enlève de la liste les fichiers impossibles à charger.
    RetirerIllisibles,
    MasquerErreurs,
    /// Envoyer aussi le micro dans le câble, en plus des sons.
    Voix(bool),
    ChoisirMicro(DeviceId),
    /// Ajoute des fichiers, ou le contenu de dossiers, à la liste. Rien n'est copié.
    Importer(Vec<PathBuf>),
    Recharger,
    /// Raccourcis refusés par Windows (déjà pris par une autre application).
    RaccourcisPris(Vec<usize>),
    /// Même chose pour les raccourcis personnalisés : fichiers concernés.
    RaccourcisRefuses(Vec<String>),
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
    /// Une par son, dans le même ordre.
    pub fiches: Arc<Vec<Fiche>>,
    pub pause: bool,
    pub chargement: bool,
    pub erreurs: Vec<String>,
    /// Sons de la liste dont le fichier n'a pas pu être chargé.
    pub illisibles: Vec<String>,
    pub raccourcis_pris: Vec<usize>,
    pub raccourcis_refuses: Vec<String>,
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
            fiches: Arc::default(),
            pause: false,
            chargement: true,
            erreurs: Vec::new(),
            illisibles: Vec::new(),
            raccourcis_pris: Vec::new(),
            raccourcis_refuses: Vec::new(),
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

/// Où trouver la liste des sons.
pub struct Emplacement {
    pub donnees: PathBuf,
    /// Dossier où les premières versions copiaient les sons.
    pub ancien: Option<PathBuf>,
}

pub struct Moteur {
    hote: Host,
    emplacement: Emplacement,
    partage: Partage,
    mesures: Arc<Mesures>,
    actions: Receiver<Action>,
    clavier: Clavier,
    sons: Banque,
    biblio: Bibliotheque,
    pause: bool,
    superposer: bool,
    egaliser: bool,
    /// `biblio` a changé depuis le dernier enregistrement.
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
        emplacement: Emplacement,
        partage: Partage,
        mesures: Arc<Mesures>,
        actions: Receiver<Action>,
        clavier: Clavier,
    ) -> Self {
        Self {
            hote: cpal::default_host(),
            emplacement,
            partage,
            mesures,
            actions,
            clavier,
            sons: Banque::default(),
            biblio: Bibliotheque::default(),
            pause: false,
            superposer: false,
            egaliser: false,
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
        match Bibliotheque::lire(&self.emplacement.donnees) {
            Ok(Some(biblio)) => self.biblio = biblio,
            Ok(None) => {
                if let Some(ancien) = &self.emplacement.ancien {
                    self.biblio = Bibliotheque::reprendre(ancien);
                }
            }
            Err(e) => erreurs.push(e),
        }
        self.charger(erreurs);
        loop {
            // Rouvrir les flux arrête les sons en cours.
            self.definir_pause(false);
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

    /// (Re)charge tous les sons de la liste. `erreurs` : messages à afficher.
    fn charger(&mut self, erreurs: Vec<String>) {
        self.partage.modifier().chargement = true;
        let mut sons = Vec::new();
        let mut illisibles = Vec::new();
        self.biblio.sons.retain(|fiche| {
            let chemin = Path::new(&fiche.fichier);
            if bibliotheque::disparu(chemin) {
                return false;
            }
            match sounds::charger(&fiche.fichier) {
                Ok(son) => sons.push(Arc::new(son)),
                Err(e) => illisibles.push(format!("{} : {e}", sounds::nom_fichier(chemin))),
            }
            true
        });
        self.remplacer_sons(sons);
        let mut etat = self.partage.modifier();
        etat.erreurs = erreurs;
        etat.illisibles = illisibles;
        etat.chargement = false;
    }

    fn importer(&mut self, chemins: Vec<PathBuf>) {
        self.partage.modifier().chargement = true;
        let mut sons = self.sons.to_vec();
        let mut erreurs = Vec::new();
        for chemin in bibliotheque::deplier(chemins) {
            match ajouter(&mut self.biblio, &chemin) {
                Ok(son) => sons.push(Arc::new(son)),
                Err(e) => erreurs.push(format!("{} : {e}", sounds::nom_fichier(&chemin))),
            }
        }
        self.remplacer_sons(sons);
        let mut etat = self.partage.modifier();
        etat.erreurs = erreurs;
        etat.chargement = false;
    }

    /// Change la liste sans relire les fichiers.
    fn remplacer_sons(&mut self, sons: Vec<Arc<Son>>) {
        self.sons = Arc::new(sons);
        self.appliquer_reglages();
        self.definir_raccourcis();
    }

    fn retirer(&mut self, fichiers: &[String]) {
        self.biblio.retirer(fichiers);
        let mut sons = self.sons.to_vec();
        sons.retain(|s| !fichiers.contains(&s.fichier));
        self.remplacer_sons(sons);
    }

    /// Transmet les réglages de la liste aux sons et à l'interface.
    fn appliquer_reglages(&mut self) {
        let mut fiches = Vec::with_capacity(self.sons.len());
        for son in self.sons.iter() {
            let Some(fiche) = self.biblio.fiche(&son.fichier) else {
                continue;
            };
            let r = &fiche.reglage;
            let gain = if self.egaliser { son.egalisation } else { 1.0 };
            son.definir_volume(r.volume * gain);
            son.definir_partie(r.debut, r.fin, r.boucle);
            fiches.push(fiche.clone());
        }
        self.a_enregistrer = true;
        let mut etat = self.partage.modifier();
        etat.sons = Arc::clone(&self.sons);
        etat.fiches = Arc::new(fiches);
    }

    fn definir_raccourcis(&self) {
        let charges = self
            .biblio
            .sons
            .iter()
            .filter(|f| self.rang(&f.fichier).is_some());
        self.clavier.definir(
            charges
                .filter_map(|f| Some((f.fichier.clone(), f.raccourci.clone()?)))
                .collect(),
        );
    }

    fn definir_pause(&mut self, pause: bool) {
        if self.pause != pause {
            self.pause = pause;
            self.partage.modifier().pause = pause;
        }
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
        if let Err(e) = self.biblio.ecrire(&self.emplacement.donnees) {
            let message = format!("liste des sons non enregistrée ({e})");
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
            Action::Jouer(i) => self.basculer(i)?,
            Action::JouerFichier(fichier) => {
                let i = self.rang(&fichier)?;
                self.basculer(i)?
            }
            Action::Ecouter(fichier) => {
                let son = self.rang(&fichier)?;
                let (flux, casque) = flux?;
                if self.pause {
                    // Sinon la reprise ne se ferait plus que pour les autres.
                    flux.ordonner(Ordre::ToutArreter);
                    self.definir_pause(false);
                }
                if let Some(retour) = &mut casque.retour {
                    retour.ordonner(Ordre::Jouer {
                        son,
                        superposer: false,
                    });
                }
                return None;
            }
            Action::ToutArreter => {
                self.definir_pause(false);
                Ordre::ToutArreter
            }
            Action::Pause => {
                let en_cours = self.sons.iter().any(|s| s.progression().is_some());
                if flux.is_none() || !en_cours {
                    return None;
                }
                self.definir_pause(!self.pause);
                Ordre::Pause(self.pause)
            }
            Action::Superposer(active) => {
                self.superposer = active;
                return None;
            }
            Action::Egaliser(active) => {
                self.egaliser = active;
                self.appliquer_reglages();
                return None;
            }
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
            Action::Regler(fichier, reglage) => {
                self.biblio.regler(&fichier, reglage);
                self.appliquer_reglages();
                return None;
            }
            Action::DefinirRaccourci(fichier, raccourci) => {
                self.biblio.definir_raccourci(&fichier, raccourci);
                self.appliquer_reglages();
                self.definir_raccourcis();
                return None;
            }
            Action::Placer(fichier, rang) => {
                let origine = self.rang(&fichier)?;
                let occupant = self.sons.get(rang)?.fichier.clone();
                self.biblio.echanger(&fichier, &occupant);
                let mut sons = self.sons.to_vec();
                sons.swap(origine, rang);
                self.remplacer_sons(sons);
                return Some(Fin::Relancer);
            }
            Action::Retirer(fichier) => {
                self.rang(&fichier)?;
                self.retirer(&[fichier]);
                return Some(Fin::Relancer);
            }
            Action::Disparus(mut fichiers) => {
                // Un fichier a pu revenir, ou être déjà retiré.
                fichiers.retain(|f| self.rang(f).is_some() && bibliotheque::disparu(Path::new(f)));
                if fichiers.is_empty() {
                    return None;
                }
                self.retirer(&fichiers);
                return Some(Fin::Relancer);
            }
            Action::RetirerIllisibles => {
                let sons = Arc::clone(&self.sons);
                self.biblio
                    .sons
                    .retain(|f| sons.iter().any(|s| s.fichier == f.fichier));
                self.a_enregistrer = true;
                self.partage.modifier().illisibles.clear();
                return None;
            }
            Action::MasquerErreurs => {
                self.partage.modifier().erreurs.clear();
                return None;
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
                self.importer(fichiers);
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
            Action::RaccourcisRefuses(liste) => {
                let mut etat = self.partage.verrou();
                if etat.raccourcis_refuses != liste {
                    etat.raccourcis_refuses = liste;
                    etat.revision += 1;
                }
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

    /// Ordre qui joue ce son, ou l'arrête s'il est en cours.
    fn basculer(&mut self, rang: usize) -> Option<Ordre> {
        if self.sons.get(rang)?.progression().is_some() {
            if !self.superposer {
                self.definir_pause(false);
                return Some(Ordre::ToutArreter);
            }
            return Some(Ordre::Arreter(rang));
        }
        self.definir_pause(false);
        Some(Ordre::Jouer {
            son: rang,
            superposer: self.superposer,
        })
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

/// Charge un fichier et l'inscrit dans la liste, sans le copier.
fn ajouter(biblio: &mut Bibliotheque, chemin: &Path) -> Result<Son, String> {
    if !sounds::extension_connue(chemin) {
        let acceptes = sounds::EXTENSIONS.join(", ");
        return Err(format!("format non pris en charge (acceptés : {acceptes})"));
    }
    let fichier = chemin.to_str().ok_or("nom de fichier non pris en charge")?;
    if biblio.contient(fichier) {
        return Err("déjà dans la liste".to_string());
    }
    let son = sounds::charger(fichier)?;
    biblio.sons.push(Fiche::new(fichier.to_string()));
    Ok(son)
}

/// Prévient le moteur quand un fichier de la liste est supprimé du disque.
/// À part, car un disque réseau lent ne doit pas retarder les sons.
pub fn suivre_fichiers(partage: &Partage, envoi: &Sender<Action>) {
    let mut suspects: Vec<String> = Vec::new();
    loop {
        std::thread::sleep(PERIODE_FICHIERS);
        let (_, sons) = partage.sons();
        let absents: Vec<String> = sons
            .iter()
            .filter(|s| bibliotheque::disparu(Path::new(&s.fichier)))
            .map(|s| s.fichier.clone())
            .collect();
        // Certains logiciels suppriment puis recréent un fichier en l'enregistrant :
        // il doit manquer deux fois de suite.
        let (confirmes, nouveaux) = absents.into_iter().partition(|f| suspects.contains(f));
        suspects = nouveaux;
        let confirmes: Vec<String> = confirmes;
        if !confirmes.is_empty() && envoi.send(Action::Disparus(confirmes)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ajoute_sans_copier_ni_doubler() {
        let base = std::env::temp_dir().join(format!("skiu-voice-import-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let wav = base.join("a.wav");
        std::fs::write(&wav, sounds::tests::wav(48_000, 1)).unwrap();
        std::fs::write(base.join("b.mp3"), "pas un mp3").unwrap();
        let mut biblio = Bibliotheque::default();
        let chemins = bibliotheque::deplier(vec![base.clone(), wav.clone(), base.join("c.txt")]);
        let resultats: Vec<_> = chemins
            .iter()
            .map(|c| ajouter(&mut biblio, c).is_ok())
            .collect();
        let fichiers = std::fs::read_dir(&base).unwrap().count();
        std::fs::remove_dir_all(&base).unwrap();

        assert_eq!(resultats, [true, false, false, false]);
        assert_eq!(biblio.sons.len(), 1);
        assert_eq!(Path::new(&biblio.sons[0].fichier), wav);
        assert_eq!(fichiers, 2, "rien ne doit être copié");
    }
}
