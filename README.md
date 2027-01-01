# SkiuVoice

Soundboard pour Discord et les jeux, sous Windows. Les sons passent par un câble virtuel (Voicemeeter ou VB-CABLE), avec ou sans ta voix.

## Fonctions

- Fichiers mp3, wav, ogg, flac, m4a et aac, lus là où ils se trouvent, sans copie. Un fichier supprimé quitte son pad.
- Raccourcis globaux : Alt+1 à Alt+9, Alt+0 pour tout arrêter, et un raccourci au choix par son.
- Pour chaque son : nom, couleur, volume, partie jouée, boucle, favori.
- Superposition de 8 sons, pause, égalisation du volume, son au hasard, recherche.
- Écoute d'un son dans ton casque seulement.

## Installer

Télécharge `SkiuVoice_…_x64-setup.exe` dans la [dernière version](https://github.com/Skillou/SkiuVoice/releases/latest). L'installateur n'est pas signé : si Windows affiche un avertissement, choisis « Informations complémentaires », puis « Exécuter quand même ».

Il faut aussi un câble virtuel, [Voicemeeter](https://vb-audio.com/Voicemeeter/) ou [VB-CABLE](https://vb-audio.com/Cable/).

## Compiler depuis les sources

Il faut [Node.js](https://nodejs.org) et [Rust](https://rustup.rs).

- `BUILD.bat` crée l'installateur dans `src-tauri\target\release\bundle\nsis`.
- `DEV.bat` lance l'application en développement.

La liste des sons est enregistrée dans `%APPDATA%\fr.ceasolutions.skiuvoix\sons.json`.

## Mises à jour

L'application lit `latest.json` dans la dernière release et n'installe que des fichiers signés. La signature utilise la clé `~/.tauri/skiuvoice.key` et son mot de passe dans `skiuvoice.key.password`, à enregistrer dans les secrets du dépôt GitHub sous `TAURI_SIGNING_PRIVATE_KEY` et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. **Sauvegarde ces deux fichiers** : sans eux, impossible de publier une mise à jour acceptée par les versions déjà installées.

## Publier une version

1. Change la version dans `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` et `src-tauri/tauri.conf.json`.
2. Décris-la dans `CHANGELOG.md`, puis vérifie avec `node scripts/version.mjs`.
3. Pousse un tag `vX.Y.Z` : GitHub compile l'installateur et publie la release.
