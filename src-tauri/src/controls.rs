//! Raccourcis clavier globaux : ils marchent même quand un jeu est au premier plan.

use std::sync::mpsc::Sender;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, RegisterHotKey};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

use crate::engine::Action;

/// Nombre de sons accessibles par Alt+1 à Alt+9.
pub const NB_RACCOURCIS: usize = 9;

/// Alt+1 à Alt+9 jouent un son, Alt+0 arrête tout. Ctrl+Alt est évité : sur un clavier
/// français c'est AltGr, qui sert à taper @, # ou {.
///
/// Bloque le thread appelant, auquel Windows envoie les raccourcis.
pub fn ecouter_raccourcis(envoi: &Sender<Action>) {
    let mut pris = Vec::new();
    for chiffre in 0..=NB_RACCOURCIS {
        // Le code des touches 0 à 9 est leur code ASCII, y compris en AZERTY.
        let touche = u32::from(b'0') + chiffre as u32;
        // SAFETY: fenêtre nulle = les messages arrivent dans la file de ce thread.
        let ok = unsafe {
            RegisterHotKey(
                std::ptr::null_mut(),
                chiffre as i32,
                MOD_ALT | MOD_NOREPEAT,
                touche,
            )
        };
        if ok == 0 {
            pris.push(chiffre);
        }
    }
    if !pris.is_empty() && envoi.send(Action::RaccourcisPris(pris)).is_err() {
        return;
    }

    let mut message = MSG::default();
    // SAFETY: `message` est valide et appartient à ce thread. 0 = fin, -1 = erreur.
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        if message.message != WM_HOTKEY {
            continue;
        }
        let action = match message.wParam {
            0 => Action::ToutArreter,
            n => Action::Jouer(n - 1),
        };
        if envoi.send(action).is_err() {
            return;
        }
    }
}
