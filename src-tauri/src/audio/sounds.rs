//! Chargement des fichiers audio du soundboard, convertis en mono f32 48 kHz.
//!
//! Tout est décodé à l'avance : les callbacks audio n'ont plus qu'à lire la mémoire.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, Resampler, SincInterpolationParameters, WindowFunction};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

use super::FREQUENCE_INTERNE;

pub const EXTENSIONS: [&str; 6] = ["mp3", "wav", "ogg", "flac", "m4a", "aac"];
/// Une minute occupe environ 11 Mo en mémoire.
const DUREE_MAX_MINUTES: usize = 10;

pub struct Son {
    /// Nom affiché, sans extension.
    pub nom: String,
    /// Nom du fichier : identifie le son dans le dossier.
    pub fichier: String,
    pub echantillons: Vec<f32>,
    /// Nombre d'échantillons déjà joués, 0 si le son est arrêté. Écrit par le mixeur.
    pub joues: AtomicU32,
    /// Volume propre à ce son (bits d'un f32), lu en direct par les mixeurs.
    volume: AtomicU32,
}

impl Son {
    pub fn new(nom: String, fichier: String, echantillons: Vec<f32>) -> Self {
        Self {
            nom,
            fichier,
            echantillons,
            joues: AtomicU32::new(0),
            volume: AtomicU32::new(1.0_f32.to_bits()),
        }
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Relaxed))
    }

    pub fn definir_volume(&self, volume: f32) {
        self.volume.store(volume.to_bits(), Relaxed);
    }

    pub fn secondes(&self) -> f64 {
        self.echantillons.len() as f64 / f64::from(FREQUENCE_INTERNE)
    }

    /// Avancement de la lecture, de 0 à 1, ou `None` si le son est arrêté.
    pub fn progression(&self) -> Option<f32> {
        match self.joues.load(Relaxed) {
            0 => None,
            joues => Some(joues as f32 / self.echantillons.len() as f32),
        }
    }
}

/// Sons chargés, partagés avec les callbacks audio.
pub type Banque = Arc<Vec<Arc<Son>>>;

/// Charge les sons du dossier, triés par nom. Les fichiers illisibles sont renvoyés à
/// part, sous forme de messages, sans empêcher les autres de marcher.
pub fn charger_dossier(dossier: &Path) -> io::Result<(Vec<Son>, Vec<String>)> {
    std::fs::create_dir_all(dossier)?;
    let mut fichiers: Vec<PathBuf> = std::fs::read_dir(dossier)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| f.is_file() && extension_connue(f))
        .collect();
    fichiers.sort_by_key(|f| f.to_string_lossy().to_lowercase());

    let mut sons = Vec::new();
    let mut erreurs = Vec::new();
    for fichier in fichiers {
        match charger(&fichier) {
            Ok(son) => sons.push(son),
            Err(e) => erreurs.push(format!("{} : {e}", nom_fichier(&fichier))),
        }
    }
    Ok((sons, erreurs))
}

fn nom_fichier(fichier: &Path) -> String {
    fichier
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn extension_connue(fichier: &Path) -> bool {
    fichier
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

fn charger(fichier: &Path) -> Result<Son, String> {
    let (mono, frequence) = decoder(fichier)?;
    let nom = fichier.file_stem().unwrap_or_default().to_string_lossy();
    Ok(Son::new(
        nom.into_owned(),
        nom_fichier(fichier),
        convertir(mono, frequence)?,
    ))
}

/// Décode un fichier en mono, à sa fréquence d'origine.
fn decoder(fichier: &Path) -> Result<(Vec<f32>, u32), String> {
    let source = File::open(fichier).map_err(|e| format!("ouverture impossible ({e})"))?;
    let flux = MediaSourceStream::new(Box::new(source), Default::default());
    let mut indice = Hint::new();
    if let Some(extension) = fichier.extension().and_then(|e| e.to_str()) {
        indice.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&indice, flux, Default::default(), Default::default())
        .map_err(|e| format!("format non reconnu ({e})"))?;
    let piste = format
        .default_track(TrackType::Audio)
        .ok_or("aucune piste audio")?;
    let id = piste.id;
    let parametres = piste
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or("codec inconnu")?;
    let mut decodeur = symphonia::default::get_codecs()
        .make_audio_decoder(parametres, &AudioDecoderOptions::default())
        .map_err(|e| format!("codec non pris en charge ({e})"))?;

    let mut mono = Vec::new();
    let mut frequence = 0;
    let mut paquet_decode: Vec<f32> = Vec::new();
    // Une erreur de lecture en cours de route équivaut à la fin : on garde le début.
    while let Ok(Some(paquet)) = format.next_packet() {
        if paquet.track_id != id {
            continue;
        }
        let tampon = match decodeur.decode(&paquet) {
            Ok(tampon) => tampon,
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let canaux = tampon.spec().channels().count().max(1);
        if frequence == 0 {
            frequence = tampon.spec().rate();
        } else if frequence != tampon.spec().rate() {
            return Err("la fréquence change en cours de fichier".to_string());
        }
        tampon.copy_to_vec_interleaved(&mut paquet_decode);
        mono.extend(paquet_decode.chunks_exact(canaux).map(|trame| {
            let moyenne = trame.iter().sum::<f32>() / canaux as f32;
            if moyenne.is_finite() { moyenne } else { 0.0 }
        }));
        if mono.len() > DUREE_MAX_MINUTES * 60 * frequence as usize {
            return Err(format!("trop long (maximum {DUREE_MAX_MINUTES} minutes)"));
        }
    }
    if mono.is_empty() || frequence == 0 {
        return Err("aucun son dans ce fichier".to_string());
    }
    Ok((mono, frequence))
}

fn convertir(mono: Vec<f32>, frequence: u32) -> Result<Vec<f32>, String> {
    if frequence == FREQUENCE_INTERNE {
        return Ok(mono);
    }
    let erreur = |e: String| format!("conversion de fréquence impossible ({e})");
    let mut conversion = Async::<f32>::new_sinc(
        f64::from(FREQUENCE_INTERNE) / f64::from(frequence),
        1.0,
        &SincInterpolationParameters::new(128, WindowFunction::Blackman2),
        1024,
        1,
        FixedAsync::Input,
    )
    .map_err(|e| erreur(e.to_string()))?;

    let taille = conversion.process_all_needed_output_len(mono.len());
    let mut resultat = vec![0.0; taille];
    let source = InterleavedSlice::new(&mono, 1, mono.len()).map_err(|e| erreur(e.to_string()))?;
    let mut cible =
        InterleavedSlice::new_mut(&mut resultat, 1, taille).map_err(|e| erreur(e.to_string()))?;
    let (_, produits) = conversion
        .process_all_into_buffer(&source, &mut cible, mono.len(), None)
        .map_err(|e| erreur(e.to_string()))?;
    resultat.truncate(produits);
    Ok(resultat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Fichier WAV 16 bits stéréo contenant un sinus de 440 Hz.
    fn wav(frequence: u32, secondes: u32) -> Vec<u8> {
        let trames = frequence * secondes;
        let taille = trames * 4;
        let mut f = Vec::new();
        f.extend(b"RIFF");
        f.extend((36 + taille).to_le_bytes());
        f.extend(b"WAVEfmt ");
        f.extend(16_u32.to_le_bytes());
        f.extend(1_u16.to_le_bytes());
        f.extend(2_u16.to_le_bytes());
        f.extend(frequence.to_le_bytes());
        f.extend((frequence * 4).to_le_bytes());
        f.extend(4_u16.to_le_bytes());
        f.extend(16_u16.to_le_bytes());
        f.extend(b"data");
        f.extend(taille.to_le_bytes());
        for i in 0..trames {
            let phase = TAU * 440.0 * f64::from(i) / f64::from(frequence);
            let e = (phase.sin() * 16_000.0) as i16;
            f.extend(e.to_le_bytes());
            f.extend(e.to_le_bytes());
        }
        f
    }

    #[test]
    fn charge_convertit_et_ignore_les_fichiers_casses() {
        let dossier = std::env::temp_dir().join(format!("skiu-voice-test-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(dossier.join("b.wav"), wav(44_100, 2)).unwrap();
        std::fs::write(dossier.join("A.WAV"), wav(48_000, 1)).unwrap();
        std::fs::write(dossier.join("casse.mp3"), b"pas un mp3").unwrap();
        std::fs::write(dossier.join("notes.txt"), b"rien").unwrap();
        let resultat = charger_dossier(&dossier);
        std::fs::remove_dir_all(&dossier).unwrap();

        let (sons, erreurs) = resultat.unwrap();
        let noms: Vec<_> = sons.iter().map(|s| s.nom.as_str()).collect();
        assert_eq!(noms, ["A", "b"]);
        assert_eq!(erreurs.len(), 1, "{erreurs:?}");
        assert!((sons[0].secondes() - 1.0).abs() < 0.001);
        assert!((sons[1].secondes() - 2.0).abs() < 0.001);
        for son in sons.iter() {
            let e = &son.echantillons;
            let passages = e.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count();
            assert!((passages as f64 / son.secondes() - 440.0).abs() < 2.0);
            let crete = e.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!((0.47..0.51).contains(&crete), "{crete}");
        }
    }
}
