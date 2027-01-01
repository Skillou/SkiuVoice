//! Envoi d'un fichier dans la Corbeille de Windows, d'où il peut être restauré.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};

/// `fichier` : chemin complet.
pub fn jeter(fichier: &Path) -> Result<(), String> {
    // Windows attend une liste de chemins, terminée par un zéro supplémentaire.
    let chemin: Vec<u16> = fichier.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: chemin.as_ptr(),
        // WANTNUKEWARNING : Windows demande avant une suppression sans retour possible.
        fFlags: (FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_NOERRORUI
            | FOF_SILENT
            | FOF_WANTNUKEWARNING) as u16,
        ..Default::default()
    };
    // SAFETY : la structure et le chemin restent valides pendant l'appel.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 {
        return Err(format!("suppression impossible (code {code})"));
    }
    if operation.fAnyOperationsAborted != 0 {
        return Err("suppression annulée".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "laisse un fichier dans la Corbeille : cargo test -- --ignored"]
    fn jette_un_fichier() {
        let nom = format!("skiu-voice 💀 test-{}.mp3", std::process::id());
        let fichier = std::env::temp_dir().join(nom);
        std::fs::write(&fichier, "test").unwrap();
        assert_eq!(jeter(&fichier), Ok(()));
        assert!(!fichier.exists());
        assert!(jeter(&fichier).is_err());
    }
}
