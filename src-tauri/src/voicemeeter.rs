//! Lit, et corrige à la demande, les réglages de Voicemeeter qui décident qui entend les sons.
//!
//! Passe par `VoicemeeterRemote64.dll`, fournie avec Voicemeeter. Rien n'est modifié sans
//! un clic de l'utilisateur.

use std::ffi::{CString, c_char, c_long};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use libloading::Library;

use crate::engine::Partage;

const PERIODE: Duration = Duration::from_secs(1);
/// Sorties physiques : casque, enceintes.
const SORTIES_DIRECTES: [&str; 3] = ["A1", "A2", "A3"];

/// Où part la tranche qui reçoit les sons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Routage {
    /// Pas de Voicemeeter, ou état illisible : rien à signaler.
    Inconnu,
    Ferme,
    /// Les autres n'entendent rien.
    Muet,
    /// Les autres entendent, mais l'utilisateur entend tout en double.
    Double,
    Bon,
}

type Connexion = unsafe extern "system" fn() -> c_long;
type LireType = unsafe extern "system" fn(*mut c_long) -> c_long;
type Lire = unsafe extern "system" fn(*const c_char, *mut f32) -> c_long;
type Ecrire = unsafe extern "system" fn(*const c_char, f32) -> c_long;

struct Voicemeeter {
    deconnecter: Connexion,
    modifie: Connexion,
    lire_type: LireType,
    lire: Lire,
    ecrire: Ecrire,
    /// Garde la DLL chargée tant que les fonctions ci-dessus servent.
    _dll: Library,
}

impl Voicemeeter {
    fn ouvrir() -> Option<Self> {
        let programmes = std::env::var_os("ProgramFiles(x86)")?;
        let chemin = PathBuf::from(programmes).join(r"VB\Voicemeeter\VoicemeeterRemote64.dll");
        // SAFETY : DLL officielle ; les signatures suivent VoicemeeterRemote.h.
        unsafe {
            let dll = Library::new(chemin).ok()?;
            let connecter: Connexion = *dll.get(b"VBVMR_Login\0").ok()?;
            let api = Self {
                deconnecter: *dll.get(b"VBVMR_Logout\0").ok()?,
                modifie: *dll.get(b"VBVMR_IsParametersDirty\0").ok()?,
                lire_type: *dll.get(b"VBVMR_GetVoicemeeterType\0").ok()?,
                lire: *dll.get(b"VBVMR_GetParameterFloat\0").ok()?,
                ecrire: *dll.get(b"VBVMR_SetParameterFloat\0").ok()?,
                _dll: dll,
            };
            // 1 : connecté, mais Voicemeeter n'est pas encore lancé.
            matches!(connecter(), 0 | 1).then_some(api)
        }
    }

    /// Rafraîchit les valeurs et donne l'édition, ou `None` si Voicemeeter est fermé.
    fn edition(&self) -> Option<c_long> {
        let mut edition = 0;
        // SAFETY : pointeur valide pendant l'appel.
        let ok = unsafe { (self.modifie)() >= 0 && (self.lire_type)(&mut edition) == 0 };
        ok.then_some(edition)
    }

    fn actif(&self, tranche: usize, reglage: &str) -> Option<bool> {
        let nom = CString::new(format!("Strip[{tranche}].{reglage}")).ok()?;
        let mut valeur = 0.0;
        // SAFETY : chaîne terminée par zéro et pointeur valide pendant l'appel.
        let ok = unsafe { (self.lire)(nom.as_ptr(), &mut valeur) == 0 };
        ok.then_some(valeur > 0.5)
    }

    fn regler(&self, tranche: usize, reglage: &str, actif: bool) {
        if let Ok(nom) = CString::new(format!("Strip[{tranche}].{reglage}")) {
            // SAFETY : chaîne terminée par zéro. Un échec se verra à la lecture suivante.
            unsafe { (self.ecrire)(nom.as_ptr(), f32::from(u8::from(actif))) };
        }
    }

    fn routage(&self, tranche: usize) -> Routage {
        let (Some(b1), Some(coupe)) = (self.actif(tranche, "B1"), self.actif(tranche, "Mute"))
        else {
            return Routage::Inconnu;
        };
        // A2 et A3 n'existent pas dans toutes les éditions.
        let direct = SORTIES_DIRECTES
            .iter()
            .any(|a| self.actif(tranche, a) == Some(true));
        juger(b1 && !coupe, direct)
    }
}

impl Drop for Voicemeeter {
    fn drop(&mut self) {
        // SAFETY : la DLL est encore chargée.
        unsafe { (self.deconnecter)() };
    }
}

fn juger(vers_discord: bool, direct: bool) -> Routage {
    match (vers_discord, direct) {
        (false, _) => Routage::Muet,
        (true, true) => Routage::Double,
        (true, false) => Routage::Bon,
    }
}

/// Numéro de la tranche de l'entrée virtuelle `cable`, selon l'édition de Voicemeeter.
fn tranche(edition: c_long, cable: &str) -> Option<usize> {
    let aux = cable.to_lowercase().starts_with("voicemeeter aux input");
    match (edition, aux) {
        (1, false) => Some(2),
        (2, _) => Some(3 + usize::from(aux)),
        // Potato, en 32 et 64 bits.
        (3 | 6, _) => Some(5 + usize::from(aux)),
        _ => None,
    }
}

/// Tourne dans son propre thread. Chaque message reçu demande de corriger les réglages.
pub fn suivre(partage: &Partage, demandes: &Receiver<()>) {
    let mut api = None;
    loop {
        let corriger = match demandes.recv_timeout(PERIODE) {
            Ok(()) => true,
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let cable = partage
            .nom_cable()
            .filter(|n| n.to_lowercase().starts_with("voicemeeter"));
        let Some(cable) = cable else {
            partage.definir_routage(Routage::Inconnu);
            continue;
        };
        if api.is_none() {
            api = Voicemeeter::ouvrir();
        }
        let Some(vm) = &api else {
            partage.definir_routage(Routage::Inconnu);
            continue;
        };
        let routage = match vm.edition().map(|e| tranche(e, &cable)) {
            None => Routage::Ferme,
            Some(None) => Routage::Inconnu,
            Some(Some(t)) => {
                if corriger {
                    vm.regler(t, "Mute", false);
                    vm.regler(t, "B1", true);
                    for a in SORTIES_DIRECTES {
                        vm.regler(t, a, false);
                    }
                    // Voicemeeter applique les changements avec un léger retard ; le
                    // prochain tour lira les vraies valeurs.
                    continue;
                }
                vm.routage(t)
            }
        };
        partage.definir_routage(routage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouve_la_tranche_selon_l_edition() {
        let (aux, principale) = (
            "Voicemeeter AUX Input (VB-Audio Voicemeeter VAIO)",
            "Voicemeeter Input (VB-Audio Voicemeeter VAIO)",
        );
        assert_eq!(tranche(1, principale), Some(2));
        assert_eq!(tranche(1, aux), None);
        assert_eq!(tranche(2, principale), Some(3));
        assert_eq!(tranche(2, aux), Some(4));
        assert_eq!(tranche(3, aux), Some(6));
    }

    #[test]
    fn signale_d_abord_que_les_autres_n_entendent_rien() {
        assert_eq!(juger(false, true), Routage::Muet);
        assert_eq!(juger(true, true), Routage::Double);
        assert_eq!(juger(true, false), Routage::Bon);
    }
}
