//! Ouverture des flux audio : sons (+ micro -> pont, si la voix est activée) -> câble virtuel.
//! Les sons, jamais la voix, sont aussi envoyés vers la sortie par défaut (retour casque).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, DeviceId, ErrorKind, FromSample, Host, SampleFormat, SizedSample, Stream,
    StreamConfig,
};

use super::FREQUENCE_INTERNE;
use super::buffers::{Entree, Mesures, Sortie, creer_pont};
use super::mixer::{Ordre, creer_mixeur};
use super::sounds::Banque;
use rtrb::Producer;

const DELAI_OUVERTURE: Option<Duration> = Some(Duration::from_secs(5));

const PANNE_AUCUNE: u8 = 0;
const PANNE_DEBRANCHE: u8 = 1;
const PANNE_FORMAT: u8 = 2;
const PANNE_AUTRE: u8 = 3;

/// Les flux en marche. Les détruire arrête le son.
pub struct Flux {
    _micro: Option<Stream>,
    _sortie: Stream,
    ordres: Producer<Ordre>,
    panne: Arc<AtomicU8>,
}

impl Flux {
    pub fn ordonner(&mut self, ordre: Ordre) {
        // File pleine : le callback est bloqué, la surveillance va s'en apercevoir.
        let _ = self.ordres.push(ordre);
    }

    /// Message expliquant la panne, ou `None` si tout va bien.
    pub fn panne(&self) -> Option<&'static str> {
        match self.panne.load(Relaxed) {
            PANNE_AUCUNE => None,
            PANNE_DEBRANCHE => Some("un périphérique audio a été débranché ou désactivé"),
            PANNE_FORMAT => Some("Windows a changé le format d'un périphérique audio"),
            _ => Some("erreur du système audio de Windows"),
        }
    }
}

/// Signale les erreurs par atomique : cette fonction est appelée par le thread audio.
fn gestion_erreurs(
    panne: &Arc<AtomicU8>,
    mesures: &Arc<Mesures>,
) -> impl FnMut(cpal::Error) + Send + 'static {
    let panne = Arc::clone(panne);
    let mesures = Arc::clone(mesures);
    move |erreur| match erreur.kind() {
        ErrorKind::Xrun => {
            mesures.pertes_systeme.fetch_add(1, Relaxed);
        }
        // Le son continue dans ces deux cas.
        ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
        ErrorKind::DeviceNotAvailable => panne.store(PANNE_DEBRANCHE, Relaxed),
        ErrorKind::StreamInvalidated => panne.store(PANNE_FORMAT, Relaxed),
        _ => panne.store(PANNE_AUTRE, Relaxed),
    }
}

fn ouvrir_micro<T>(
    micro: &Device,
    config: StreamConfig,
    mut entree: Entree,
    erreurs: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let canaux = usize::from(config.channels);
    micro.build_input_stream(
        config,
        move |donnees: &[T], _| entree.ecrire(donnees, canaux),
        erreurs,
        DELAI_OUVERTURE,
    )
}

/// Retour casque : fait entendre les sons à l'utilisateur, sans sa voix.
pub struct Retour {
    _sortie: Stream,
    ordres: Producer<Ordre>,
    panne: Arc<AtomicU8>,
    pub nom: String,
}

impl Retour {
    pub fn ordonner(&mut self, ordre: Ordre) {
        let _ = self.ordres.push(ordre);
    }

    pub fn en_panne(&self) -> bool {
        self.panne.load(Relaxed) != PANNE_AUCUNE
    }
}

/// Ouvre le retour casque sur la sortie par défaut de Windows.
pub fn demarrer_retour(
    hote: &Host,
    cable: &DeviceId,
    sons: &Banque,
    volume: f32,
) -> Result<Retour, String> {
    let casque = hote
        .default_output_device()
        .ok_or("aucune sortie audio par défaut")?;
    if casque.id().ok().as_ref() == Some(cable) {
        return Err(
            "la sortie par défaut de Windows est le câble virtuel. Choisis ton casque".to_string(),
        );
    }
    let config = config_sortie(&casque, "casque")?;
    let canaux = usize::from(config.channels);
    let (ordres, mut mixeur) = creer_mixeur(Arc::clone(sons), volume, false);
    let panne = Arc::new(AtomicU8::new(PANNE_AUCUNE));
    let sortie = casque
        .build_output_stream(
            config,
            move |tampon: &mut [f32], _| {
                tampon.fill(0.0);
                mixeur.ajouter(tampon, canaux);
            },
            // Mesures à part : une perte ici ne concerne pas le câble.
            gestion_erreurs(&panne, &Arc::default()),
            DELAI_OUVERTURE,
        )
        .map_err(|e| expliquer("casque", &e))?;
    sortie.play().map_err(|e| expliquer("casque", &e))?;
    Ok(Retour {
        _sortie: sortie,
        ordres,
        panne,
        nom: casque
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_default(),
    })
}

/// Les sorties sont toujours ouvertes en f32 48 kHz : Windows convertit si besoin.
fn config_sortie(sortie: &Device, quoi: &str) -> Result<StreamConfig, String> {
    Ok(StreamConfig {
        channels: sortie
            .default_output_config()
            .map_err(|e| expliquer(quoi, &e))?
            .channels(),
        sample_rate: FREQUENCE_INTERNE,
        buffer_size: BufferSize::Default,
    })
}

/// `micro` : `None` pour n'envoyer que les sons.
pub fn demarrer(
    micro: Option<&Device>,
    cable: &Device,
    mesures: &Arc<Mesures>,
    sons: &Banque,
    volume: f32,
) -> Result<Flux, String> {
    let config_sortie = config_sortie(cable, "câble virtuel")?;
    let panne = Arc::new(AtomicU8::new(PANNE_AUCUNE));
    let (flux_micro, mut voix) = match micro {
        Some(micro) => {
            let (flux, voix) = preparer_voix(micro, &panne, mesures)?;
            (Some(flux), Some(voix))
        }
        None => (None, None),
    };

    let (ordres, mut mixeur) = creer_mixeur(Arc::clone(sons), volume, true);
    let appels = Arc::clone(mesures);
    let canaux_sortie = usize::from(config_sortie.channels);
    let flux_sortie = cable
        .build_output_stream(
            config_sortie,
            move |tampon: &mut [f32], _| {
                match &mut voix {
                    Some(voix) => voix.remplir(tampon, canaux_sortie),
                    None => {
                        tampon.fill(0.0);
                        appels.appels_sortie.fetch_add(1, Relaxed);
                    }
                }
                mixeur.ajouter(tampon, canaux_sortie);
            },
            gestion_erreurs(&panne, mesures),
            DELAI_OUVERTURE,
        )
        .map_err(|e| expliquer("câble virtuel", &e))?;

    flux_sortie
        .play()
        .map_err(|e| expliquer("câble virtuel", &e))?;
    if let Some(flux) = &flux_micro {
        flux.play().map_err(|e| expliquer("micro", &e))?;
    }

    Ok(Flux {
        _micro: flux_micro,
        _sortie: flux_sortie,
        ordres,
        panne,
    })
}

/// Ouvre le micro, sans le démarrer, et le pont qui le relie au câble.
fn preparer_voix(
    micro: &Device,
    panne: &Arc<AtomicU8>,
    mesures: &Arc<Mesures>,
) -> Result<(Stream, Sortie), String> {
    let format = micro
        .default_input_config()
        .map_err(|e| expliquer("micro", &e))?;
    let config = StreamConfig {
        buffer_size: BufferSize::Default,
        ..format.config()
    };
    let (entree, sortie) = creer_pont(config.sample_rate, Arc::clone(mesures))
        .map_err(|e| format!("fréquence du micro non prise en charge : {e}"))?;
    let erreurs = gestion_erreurs(panne, mesures);
    let flux = match format.sample_format() {
        SampleFormat::F32 => ouvrir_micro::<f32>(micro, config, entree, erreurs),
        SampleFormat::I16 => ouvrir_micro::<i16>(micro, config, entree, erreurs),
        SampleFormat::I32 => ouvrir_micro::<i32>(micro, config, entree, erreurs),
        autre => return Err(format!("format du micro non pris en charge : {autre}")),
    }
    .map_err(|e| expliquer("micro", &e))?;
    Ok((flux, sortie))
}

/// Traduit une erreur en message utile pour l'utilisateur.
fn expliquer(quoi: &str, erreur: &cpal::Error) -> String {
    let conseil = match erreur.kind() {
        ErrorKind::PermissionDenied => {
            "accès refusé. Vérifie Paramètres Windows > Confidentialité et sécurité > \
             Microphone, et autorise les applications de bureau"
        }
        ErrorKind::DeviceBusy => {
            "déjà utilisé en mode exclusif par une autre application. Ferme-la"
        }
        ErrorKind::DeviceNotAvailable => "introuvable ou débranché",
        _ => "ouverture impossible",
    };
    format!("{quoi} : {conseil} (détail : {erreur})")
}
