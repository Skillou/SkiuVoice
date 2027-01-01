# SkiuVoice

Soundboard pour Discord et les jeux, sous Windows. Les sons passent par un câble virtuel (Voicemeeter ou VB-CABLE), avec ou sans ta voix.

## Fonctions

- Fichiers mp3, wav, ogg, flac, m4a et aac, lus là où ils se trouvent, sans copie. Un fichier supprimé quitte son pad.
- Raccourcis globaux : Alt+1 à Alt+9, Alt+0 pour tout arrêter, et un raccourci au choix par son.
- Pour chaque son : nom, couleur, volume, partie jouée, boucle, favori.
- Superposition de 8 sons, pause, égalisation du volume, son au hasard, recherche.
- Écoute d'un son dans ton casque seulement.

## Installer depuis les sources

Il faut [Node.js](https://nodejs.org), [Rust](https://rustup.rs) et un câble virtuel.

- `BUILD.bat` crée l'installateur dans `src-tauri\target\release\bundle\nsis`.
- `DEV.bat` lance l'application en développement.

La liste des sons est enregistrée dans `%APPDATA%\fr.ceasolutions.skiuvoix\sons.json`.
