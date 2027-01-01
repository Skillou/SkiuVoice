//! Recherche des micros et du câble virtuel (VB-CABLE ou Voicemeeter).

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{Device, DeviceId, Host};

/// Réglages à faire par l'utilisateur pour être entendu.
pub struct Etapes {
    /// Quand l'application n'envoie que les sons.
    pub sons_seuls: &'static [&'static str],
    /// Quand elle envoie aussi la voix.
    pub avec_voix: &'static [&'static str],
}

/// Entrées de câble reconnues (début du nom Windows), par ordre de préférence, avec
/// les étapes à afficher. L'entrée AUX de Voicemeeter passe avant la principale, qui
/// reçoit souvent déjà tout le son du PC.
const ENTREES_CABLE: [(&str, &Etapes); 3] = [
    (
        "cable input",
        &Etapes {
            sons_seuls: &[
                "Dans Discord, choisis « CABLE Output » comme micro. Les autres n'entendront \
                 que tes sons : pour parler aussi, active « Envoyer aussi ma voix ».",
            ],
            avec_voix: &["Dans Discord, choisis « CABLE Output » comme micro."],
        },
    ),
    ("voicemeeter aux input", ETAPES_VOICEMEETER),
    ("voicemeeter input", ETAPES_VOICEMEETER),
];
const VM_OUVERT: &str = "Laisse Voicemeeter ouvert.";
const VM_DISCORD: &str = "Dans Discord, choisis la sortie B1 de Voicemeeter comme micro.";
const ETAPES_VOICEMEETER: &Etapes = &Etapes {
    sons_seuls: &[
        VM_OUVERT,
        "Sur la tranche de l'entrée virtuelle ci-dessus, active B1 : c'est ce qui envoie tes \
         sons. Désactive A1, A2 et A3, sinon tu entends chaque son en double.",
        "Sur la tranche de ton vrai micro, B1 décide si les autres t'entendent parler. \
         Laisse A1, A2 et A3 désactivés pour ne pas t'entendre toi-même.",
        VM_DISCORD,
    ],
    avec_voix: &[
        VM_OUVERT,
        "Sur la tranche de l'entrée virtuelle ci-dessus, active B1 et désactive A1, A2 et A3. \
         Sinon, tu t'entends en double, avec du retard.",
        "Sur la tranche de ton vrai micro, désactive B1. Sinon, les autres t'entendent en double.",
        VM_DISCORD,
    ],
};
/// Sorties des câbles : Windows les présente comme des micros.
const SORTIES_CABLE: [&str; 2] = ["cable output", "voicemeeter"];

#[derive(Clone)]
pub struct Micro {
    pub id: DeviceId,
    pub nom: String,
    pub par_defaut: bool,
}

#[derive(Clone)]
pub struct Cable {
    pub id: DeviceId,
    pub nom: String,
    pub etapes: &'static Etapes,
}

fn nom(appareil: &Device) -> Option<String> {
    Some(appareil.description().ok()?.name().to_string())
}

fn commence_par(nom: &str, debut: &str) -> bool {
    nom.to_lowercase().starts_with(debut)
}

/// Rang de préférence d'une sortie audio, ou `None` si ce n'est pas un câble connu.
fn rang_cable(nom: &str) -> Option<usize> {
    ENTREES_CABLE
        .iter()
        .position(|(debut, _)| commence_par(nom, debut))
}

fn est_sortie_cable(nom: &str) -> bool {
    SORTIES_CABLE.iter().any(|debut| commence_par(nom, debut))
}

/// Liste les micros. Les sorties de câble sont écartées : les choisir ferait une boucle.
pub fn lister_micros(hote: &Host) -> Result<Vec<Micro>, cpal::Error> {
    let id_defaut = hote.default_input_device().and_then(|m| m.id().ok());
    let mut micros = Vec::new();
    for appareil in hote.input_devices()? {
        let (Some(nom), Ok(id)) = (nom(&appareil), appareil.id()) else {
            continue;
        };
        if est_sortie_cable(&nom) {
            continue;
        }
        let par_defaut = Some(&id) == id_defaut.as_ref();
        micros.push(Micro {
            id,
            nom,
            par_defaut,
        });
    }
    Ok(micros)
}

/// Retrouve un micro déjà choisi, par exemple après l'avoir rebranché.
pub fn trouver_micro(hote: &Host, id: &DeviceId) -> Option<Device> {
    hote.input_devices()
        .ok()?
        .find(|m| m.id().ok().as_ref() == Some(id))
}

/// Choisit le meilleur câble virtuel présent. `None` : aucun n'est installé ou actif.
pub fn choisir_cable(hote: &Host) -> Option<Cable> {
    let (rang, nom, id) = hote
        .output_devices()
        .ok()?
        .filter_map(|s| {
            let nom = nom(&s)?;
            Some((rang_cable(&nom)?, nom, s.id().ok()?))
        })
        .min_by_key(|(rang, _, _)| *rang)?;
    Some(Cable {
        id,
        nom,
        etapes: ENTREES_CABLE[rang].1,
    })
}

/// Retrouve le câble déjà choisi, pour ne pas en changer lors d'une reconnexion.
pub fn trouver_cable(hote: &Host, id: &DeviceId) -> Option<Device> {
    hote.output_devices()
        .ok()?
        .find(|s| s.id().ok().as_ref() == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_cables_par_ordre_de_preference() {
        assert_eq!(rang_cable("CABLE Input (VB-Audio Virtual Cable)"), Some(0));
        assert_eq!(
            rang_cable("Voicemeeter AUX Input (VB-Audio Voicemeeter VAIO)"),
            Some(1)
        );
        assert_eq!(
            rang_cable("VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"),
            Some(2)
        );
        assert_eq!(rang_cable("Haut-parleurs (Realtek(R) Audio)"), None);
    }

    #[test]
    fn ecarte_les_sorties_de_cable_des_micros() {
        assert!(est_sortie_cable("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(est_sortie_cable(
            "Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)"
        ));
        assert!(!est_sortie_cable("Mic Fifine (fifine Microphone)"));
    }
}
