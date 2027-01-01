//! Raccourcis clavier globaux : ils marchent même quand un jeu est au premier plan.

use std::sync::mpsc::{self, Receiver, Sender};

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
};

use crate::bibliotheque::Raccourci;
use crate::engine::Action;

/// Nombre de sons accessibles par Alt+1 à Alt+9.
const NB_RACCOURCIS: usize = 9;
/// Identifiant Windows du premier raccourci personnalisé.
const PREMIER_PERSO: usize = 100;

/// Un fichier et le raccourci qui le joue.
type Perso = (String, Raccourci);

/// Accès au thread qui reçoit les raccourcis.
pub struct Clavier {
    fil: u32,
    listes: Sender<Vec<Perso>>,
}

impl Clavier {
    /// Alt+1 à Alt+9 jouent un son, Alt+0 arrête tout.
    pub fn demarrer(envoi: Sender<Action>) -> Self {
        let (listes, reception) = mpsc::channel();
        let (pret, attente) = mpsc::channel();
        std::thread::spawn(move || ecouter(&envoi, &reception, &pret));
        Self {
            // 0 si le thread n'a pas pu démarrer : les envois seront sans effet.
            fil: attente.recv().unwrap_or(0),
            listes,
        }
    }

    /// Remplace tous les raccourcis personnalisés.
    pub fn definir(&self, liste: Vec<Perso>) {
        if self.listes.send(liste).is_ok() {
            // SAFETY : simple message, sans pointeur.
            unsafe { PostThreadMessageW(self.fil, WM_APP, 0, 0) };
        }
    }
}

fn enregistrer(id: usize, modificateurs: HOT_KEY_MODIFIERS, touche: u32) -> bool {
    // SAFETY : fenêtre nulle = les messages arrivent dans la file de ce thread.
    unsafe {
        RegisterHotKey(
            std::ptr::null_mut(),
            id as i32,
            modificateurs | MOD_NOREPEAT,
            touche,
        ) != 0
    }
}

fn ecouter(envoi: &Sender<Action>, listes: &Receiver<Vec<Perso>>, pret: &Sender<u32>) {
    let mut message = MSG::default();
    // SAFETY : `message` est valide. Cet appel crée la file de messages du thread, sans
    // laquelle `Clavier::definir` échouerait.
    let fil = unsafe {
        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let _ = pret.send(fil);

    // Le code des touches 0 à 9 est leur code ASCII, y compris en AZERTY.
    let pris: Vec<usize> = (0..=NB_RACCOURCIS)
        .filter(|&n| !enregistrer(n, MOD_ALT, u32::from(b'0') + n as u32))
        .collect();
    if !pris.is_empty() && envoi.send(Action::RaccourcisPris(pris)).is_err() {
        return;
    }

    let mut persos: Vec<Perso> = Vec::new();
    // SAFETY : `message` est valide et appartient à ce thread. 0 = fin, -1 = erreur.
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        let action = match (message.message, message.wParam) {
            (WM_APP, _) => {
                let Some(liste) = listes.try_iter().last() else {
                    continue;
                };
                for i in 0..persos.len() {
                    // SAFETY : raccourci enregistré par ce thread, ou refusé (sans effet).
                    unsafe { UnregisterHotKey(std::ptr::null_mut(), (PREMIER_PERSO + i) as i32) };
                }
                persos = liste;
                Action::RaccourcisRefuses(enregistrer_persos(&persos))
            }
            (WM_HOTKEY, 0) => Action::ToutArreter,
            (WM_HOTKEY, n) if n <= NB_RACCOURCIS => Action::Jouer(n - 1),
            (WM_HOTKEY, n) => match persos.get(n.wrapping_sub(PREMIER_PERSO)) {
                Some((fichier, _)) => Action::JouerFichier(fichier.clone()),
                None => continue,
            },
            _ => continue,
        };
        if envoi.send(action).is_err() {
            return;
        }
    }
}

/// Renvoie les fichiers dont le raccourci est refusé par Windows.
fn enregistrer_persos(persos: &[Perso]) -> Vec<String> {
    let mut refuses = Vec::new();
    for (i, (fichier, r)) in persos.iter().enumerate() {
        let mut modificateurs = 0;
        for (actif, m) in [(r.ctrl, MOD_CONTROL), (r.alt, MOD_ALT), (r.maj, MOD_SHIFT)] {
            if actif {
                modificateurs |= m;
            }
        }
        if !enregistrer(PREMIER_PERSO + i, modificateurs, r.touche) {
            refuses.push(fichier.clone());
        }
    }
    refuses
}
