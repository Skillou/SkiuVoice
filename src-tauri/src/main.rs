//! SkiuVoice : soundboard (et voix, en option) -> câble virtuel. L'interface (React) est dans `../src`.

// Pas de console noire derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod bibliotheque;
mod commands;
mod controls;
mod engine;
mod voicemeeter;

use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use audio::buffers::Mesures;
use commands::Pont;
use controls::Clavier;
use engine::{Emplacement, Moteur, Partage};
use tauri::path::PathResolver;
use tauri::webview::PageLoadEvent;
use tauri::{Manager, Wry};

fn main() {
    if let Err(message) = lancer() {
        // Sans console, une boîte de dialogue est le seul moyen d'être vu.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("SkiuVoice")
            .set_description(message)
            .show();
    }
}

fn lancer() -> Result<(), String> {
    tauri::Builder::default()
        // Deux copies ouvertes doubleraient le son : on ramène la première devant.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(fenetre) = app.get_webview_window("main") {
                let _ = fenetre.unminimize();
                let _ = fenetre.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let emplacement = emplacement(app.path())?;
            app.manage(demarrer_moteur(emplacement));
            Ok(())
        })
        // La fenêtre reste cachée jusqu'ici, pour éviter un flash blanc.
        .on_page_load(|vue, charge| {
            if charge.event() == PageLoadEvent::Finished {
                let _ = vue.window().show();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::etat,
            commands::direct,
            commands::jouer,
            commands::tout_arreter,
            commands::volume,
            commands::volume_casque,
            commands::ecouter,
            commands::pause,
            commands::superposer,
            commands::egaliser,
            commands::regler_son,
            commands::definir_raccourci,
            commands::placer,
            commands::retirer,
            commands::voix,
            commands::choisir_micro,
            commands::regler_voicemeeter,
            commands::recharger,
            commands::importer,
            commands::ajouter,
            commands::retirer_illisibles,
            commands::masquer_erreurs,
            commands::montrer,
        ])
        .run(tauri::generate_context!())
        .map_err(|e| format!("Impossible d'ouvrir la fenêtre : {e}"))
}

fn demarrer_moteur(emplacement: Emplacement) -> Pont {
    let partage = Partage::new();
    let mesures = Arc::new(Mesures::default());
    let (envoi, actions) = mpsc::channel();
    std::thread::spawn({
        let (partage, mesures) = (partage.clone(), Arc::clone(&mesures));
        let envoi = envoi.clone();
        move || {
            let clavier = Clavier::demarrer(envoi);
            Moteur::new(emplacement, partage, mesures, actions, clavier).lancer();
        }
    });
    std::thread::spawn({
        let (partage, envoi) = (partage.clone(), envoi.clone());
        move || engine::suivre_fichiers(&partage, &envoi)
    });
    let (corriger, demandes) = mpsc::channel();
    std::thread::spawn({
        let partage = partage.clone();
        move || voicemeeter::suivre(&partage, &demandes)
    });
    Pont::new(partage, mesures, envoi, corriger)
}

/// Un dossier donné en argument remplace celui des données, pour essayer l'application
/// sans toucher à sa propre liste.
fn emplacement(chemins: &PathResolver<Wry>) -> tauri::Result<Emplacement> {
    if let Some(dossier) = std::env::args_os().nth(1) {
        return Ok(Emplacement {
            donnees: PathBuf::from(dossier),
            ancien: None,
        });
    }
    let profil = std::env::var_os("USERPROFILE").map(PathBuf::from);
    Ok(Emplacement {
        donnees: chemins.app_config_dir()?,
        ancien: profil.map(|p| p.join("Music").join("Skiu Voix")),
    })
}
