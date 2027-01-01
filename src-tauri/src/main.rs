//! SkiuVoice : soundboard (et voix, en option) -> câble virtuel. L'interface (React) est dans `../src`.

// Pas de console noire derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod commands;
mod controls;
mod corbeille;
mod engine;
mod reglages;
mod voicemeeter;

use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use audio::buffers::Mesures;
use commands::Pont;
use engine::{Moteur, Partage};
use tauri::Manager;
use tauri::webview::PageLoadEvent;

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
    let dossier = dossier_sons()?;
    tauri::Builder::default()
        // Deux copies ouvertes doubleraient le son : on ramène la première devant.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(fenetre) = app.get_webview_window("main") {
                let _ = fenetre.unminimize();
                let _ = fenetre.set_focus();
            }
        }))
        .setup(move |app| {
            app.manage(demarrer_moteur(dossier));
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
            commands::volume_son,
            commands::placer,
            commands::supprimer,
            commands::voix,
            commands::choisir_micro,
            commands::regler_voicemeeter,
            commands::recharger,
            commands::importer,
            commands::ajouter,
            commands::ouvrir_dossier,
        ])
        .run(tauri::generate_context!())
        .map_err(|e| format!("Impossible d'ouvrir la fenêtre : {e}"))
}

fn demarrer_moteur(dossier: PathBuf) -> Pont {
    let partage = Partage::new();
    let mesures = Arc::new(Mesures::default());
    let (envoi, actions) = mpsc::channel();
    std::thread::spawn({
        let (dossier, partage, mesures) = (dossier.clone(), partage.clone(), Arc::clone(&mesures));
        move || Moteur::new(dossier, partage, mesures, actions).lancer()
    });
    std::thread::spawn({
        let envoi = envoi.clone();
        move || controls::ecouter_raccourcis(&envoi)
    });
    let (corriger, demandes) = mpsc::channel();
    std::thread::spawn({
        let partage = partage.clone();
        move || voicemeeter::suivre(&partage, &demandes)
    });
    Pont::new(dossier, partage, mesures, envoi, corriger)
}

/// Dossier donné en argument, sinon « Skiu Voix » dans la musique de l'utilisateur.
/// Garde l'ancien nom de l'application, pour retrouver les sons déjà importés.
fn dossier_sons() -> Result<PathBuf, String> {
    if let Some(dossier) = std::env::args_os().nth(1) {
        return Ok(PathBuf::from(dossier));
    }
    let profil = std::env::var_os("USERPROFILE").ok_or("dossier utilisateur introuvable")?;
    Ok(PathBuf::from(profil).join("Music").join("Skiu Voix"))
}
