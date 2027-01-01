//! Le pont entre le micro et la sortie.
//!
//! Le micro et le câble virtuel ont chacun leur propre horloge : « 48 000 échantillons par
//! seconde » n'est jamais exactement la même vitesse des deux côtés. On garde donc une
//! petite réserve de son entre les deux, et on accélère ou ralentit imperceptiblement la
//! lecture (0,5 % au maximum) pour que cette réserve reste stable.
//!
//! `Entree::ecrire` et `Sortie::remplir` tournent dans les callbacks audio :
//! pas d'allocation, pas de verrou, pas de log, pas d'accès disque.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};

use cpal::{FromSample, Sample};
use rtrb::{Consumer, Producer, RingBuffer};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Adjustable, Async, FixedAsync, Resampler, SincInterpolationParameters, WindowFunction,
};

use super::FREQUENCE_INTERNE;

/// Taille des blocs traités, en échantillons à 48 kHz (5 ms).
const BLOC: usize = 240;
/// Réserve visée au départ, en secondes.
const RESERVE_DEPART: f64 = 0.030;
/// À chaque coupure, la réserve visée augmente de cette valeur...
const RESERVE_PAS: f64 = 0.010;
/// ... sans jamais dépasser celle-ci.
const RESERVE_MAX: f64 = 0.250;
/// Marge gardée en plus de la taille des paquets livrés par les périphériques.
const RESERVE_MARGE: f64 = 0.010;
/// Retard toléré au-delà de la réserve visée avant de sauter du son.
const EXCES_TOLERE: f64 = 0.060;
/// Correction de vitesse maximale (0,5 %, inaudible).
const CORRECTION_MAX: f64 = 0.005;
/// Force de la correction : 10 ms d'écart donnent 0,1 % de correction.
const CORRECTION_GAIN: f64 = 0.1;
/// Durée de la file sans verrou, en secondes.
const CAPACITE: f64 = 1.0;
/// Durée du fondu à la reprise du son, en échantillons à 48 kHz (5 ms).
const FONDU: f32 = 240.0;
/// Extinction progressive du dernier échantillon lors d'une coupure (évite un clic).
const EXTINCTION: f32 = 0.98;

/// Mesures partagées avec l'affichage, uniquement par atomiques.
#[derive(Default)]
pub struct Mesures {
    /// Nombre d'appels des callbacks : sert à détecter un flux bloqué.
    pub appels_entree: AtomicU64,
    pub appels_sortie: AtomicU64,
    /// La réserve s'est vidée : le son a été coupé un court instant.
    pub coupures: AtomicU64,
    /// La réserve était trop pleine : un peu de son a été sauté.
    pub sauts: AtomicU64,
    /// Pertes signalées par Windows lui-même.
    pub pertes_systeme: AtomicU64,
    /// Réserve moyenne, en microsecondes.
    pub reserve_us: AtomicU32,
    /// Correction de vitesse actuelle, en millionièmes.
    pub correction_ppm: AtomicI32,
    crete_entree: AtomicU32,
    crete_sortie: AtomicU32,
    /// Plus gros paquet reçu du micro, en échantillons.
    paquet_entree: AtomicU32,
}

impl Mesures {
    /// Plus forts niveaux (entrée, sortie) depuis le dernier appel, de 0 à 1.
    pub fn prendre_cretes(&self) -> (f32, f32) {
        (
            f32::from_bits(self.crete_entree.swap(0, Relaxed)),
            f32::from_bits(self.crete_sortie.swap(0, Relaxed)),
        )
    }
}

/// Retient la valeur la plus forte. Pour des f32 positifs, comparer les bits
/// revient à comparer les nombres.
fn retenir_crete(cible: &AtomicU32, valeur: f32) {
    cible.fetch_max(valeur.to_bits(), Relaxed);
}

/// Côté micro.
pub struct Entree {
    file: Producer<f32>,
    mesures: Arc<Mesures>,
}

/// Côté câble virtuel.
pub struct Sortie {
    file: Consumer<f32>,
    conversion: Async<f32>,
    mesures: Arc<Mesures>,
    frequence_entree: f64,

    /// Son lu dans la file, avant conversion.
    brut: Vec<f32>,
    /// Son converti en mono 48 kHz. Les effets de voix s'appliqueront ici.
    bloc: [f32; BLOC],
    position: usize,

    en_attente: bool,
    /// Fondu d'entrée. Négatif = on patiente que l'ancien son sorte du convertisseur.
    gain: f32,
    dernier: f32,
    /// Fin du son précédent, qui s'éteint doucement après une rupture.
    queue: f32,
    reserve_visee: f64,
    reserve_lissee: f64,
    /// Plus gros paquet demandé par la sortie pendant la lecture, en secondes.
    paquet_sortie: f64,
}

/// Crée les deux extrémités du pont pour un micro à `frequence_entree` Hz.
pub fn creer_pont(
    frequence_entree: u32,
    mesures: Arc<Mesures>,
) -> Result<(Entree, Sortie), rubato::ResamplerConstructionError> {
    let frequence = f64::from(frequence_entree);
    let conversion = Async::new_sinc(
        f64::from(FREQUENCE_INTERNE) / frequence,
        1.0 + 2.0 * CORRECTION_MAX,
        &SincInterpolationParameters::new(128, WindowFunction::Blackman2),
        BLOC,
        1,
        FixedAsync::Output,
    )?;
    let (producteur, consommateur) = RingBuffer::new((frequence * CAPACITE) as usize);
    let brut = vec![0.0; conversion.input_frames_max()];
    Ok((
        Entree {
            file: producteur,
            mesures: Arc::clone(&mesures),
        },
        Sortie {
            file: consommateur,
            conversion,
            mesures,
            frequence_entree: frequence,
            brut,
            bloc: [0.0; BLOC],
            position: BLOC,
            en_attente: true,
            gain: 0.0,
            dernier: 0.0,
            queue: 0.0,
            reserve_visee: RESERVE_DEPART,
            reserve_lissee: RESERVE_DEPART,
            paquet_sortie: 0.0,
        },
    ))
}

impl Entree {
    /// Callback du micro : mélange les canaux en mono et range le son dans la file.
    pub fn ecrire<T>(&mut self, donnees: &[T], canaux: usize)
    where
        T: Sample,
        f32: FromSample<T>,
    {
        self.mesures.appels_entree.fetch_add(1, Relaxed);
        let canaux = canaux.max(1);
        self.mesures
            .paquet_entree
            .fetch_max((donnees.len() / canaux) as u32, Relaxed);
        let mut crete = 0.0_f32;
        for trame in donnees.chunks_exact(canaux) {
            let somme: f32 = trame.iter().map(|&e| f32::from_sample(e)).sum();
            let mut mono = somme / trame.len() as f32;
            if !mono.is_finite() {
                mono = 0.0;
            }
            crete = crete.max(mono.abs());
            // File pleine : la sortie est arrêtée. On jette le son ; `Sortie` se
            // resynchronisera et comptera le saut quand elle repartira.
            let _ = self.file.push(mono);
        }
        retenir_crete(&self.mesures.crete_entree, crete);
    }
}

impl Sortie {
    /// Callback de sortie : remplit tout le buffer, avec du silence si le son manque.
    pub fn remplir(&mut self, sortie: &mut [f32], canaux: usize) {
        self.mesures.appels_sortie.fetch_add(1, Relaxed);
        let canaux = canaux.max(1);
        self.surveiller_reserve(sortie.len() / canaux);

        let mut crete = 0.0_f32;
        for trame in sortie.chunks_mut(canaux) {
            let echantillon = self.suivant();
            crete = crete.max(echantillon.abs());
            trame.fill(echantillon);
        }
        retenir_crete(&self.mesures.crete_sortie, crete);
    }

    /// Mesure la réserve, puis ajuste la vitesse de lecture en conséquence.
    fn surveiller_reserve(&mut self, trames: usize) {
        let mut reserve = self.file.slots() as f64 / self.frequence_entree;

        let duree = trames as f64 / f64::from(FREQUENCE_INTERNE);

        if self.en_attente {
            // La réserve doit couvrir au moins un paquet de chaque côté, plus une marge.
            let paquet_entree =
                f64::from(self.mesures.paquet_entree.load(Relaxed)) / self.frequence_entree;
            self.reserve_visee = self
                .reserve_visee
                .max(paquet_entree + self.paquet_sortie + RESERVE_MARGE)
                .min(RESERVE_MAX);
            if reserve < self.reserve_visee {
                return;
            }
            self.garder_seulement(self.reserve_visee);
            reserve = self.reserve_visee;
            self.reserve_lissee = reserve;
            self.adoucir_rupture();
            self.en_attente = false;
        } else if reserve > self.reserve_visee + EXCES_TOLERE {
            self.mesures.sauts.fetch_add(1, Relaxed);
            self.garder_seulement(self.reserve_visee);
            reserve = self.reserve_visee;
            self.reserve_lissee = reserve;
            self.adoucir_rupture();
        }

        self.paquet_sortie = self.paquet_sortie.max(duree);

        // Moyenne sur environ une seconde : la réserve varie par paquets de 10 ms.
        self.reserve_lissee += (reserve - self.reserve_lissee) * duree.min(1.0);

        let ecart = self.reserve_lissee - self.reserve_visee;
        let correction = (ecart * CORRECTION_GAIN).clamp(-CORRECTION_MAX, CORRECTION_MAX);
        // Trop de réserve : lire plus vite, donc produire moins de son par échantillon lu.
        // Une erreur est impossible ici, la correction restant dans la plage permise.
        let _ = self
            .conversion
            .set_resample_ratio_relative(1.0 - correction, true);

        self.mesures
            .reserve_us
            .store((self.reserve_lissee * 1e6) as u32, Relaxed);
        self.mesures
            .correction_ppm
            .store((correction * 1e6) as i32, Relaxed);
    }

    /// Jette le son le plus ancien pour ne garder que `secondes` de réserve.
    fn garder_seulement(&mut self, secondes: f64) {
        let garder = (secondes * self.frequence_entree) as usize;
        let en_trop = self.file.slots().saturating_sub(garder);
        if let Ok(morceau) = self.file.read_chunk(en_trop) {
            morceau.commit_all();
        }
    }

    /// Prépare une transition sans clic entre l'ancien son et le nouveau.
    fn adoucir_rupture(&mut self) {
        self.queue = self.dernier;
        self.gain = -2.0 * self.conversion.output_delay() as f32 / FONDU;
        self.position = BLOC;
    }

    fn suivant(&mut self) -> f32 {
        if self.position == BLOC && !self.en_attente {
            self.convertir_bloc();
        }
        self.queue *= EXTINCTION;
        if self.queue.abs() < 1e-6 {
            self.queue = 0.0;
        }
        let mut echantillon = self.queue;
        if !self.en_attente {
            self.gain = (self.gain + 1.0 / FONDU).min(1.0);
            echantillon += self.bloc[self.position] * self.gain.max(0.0);
            self.position += 1;
        }
        self.dernier = echantillon.clamp(-1.0, 1.0);
        self.dernier
    }

    /// Prépare 5 ms de son. S'il en manque, passe en attente le temps de refaire la réserve.
    fn convertir_bloc(&mut self) {
        let besoin = self.conversion.input_frames_next();
        let pret = self
            .brut
            .get_mut(..besoin)
            .is_some_and(|brut| self.file.pop_entire_slice(brut).is_ok());
        if !pret {
            self.mesures.coupures.fetch_add(1, Relaxed);
            self.reserve_visee = (self.reserve_visee + RESERVE_PAS).min(RESERVE_MAX);
            self.queue = self.dernier;
            self.en_attente = true;
            return;
        }

        let converti = match (
            InterleavedSlice::new(&self.brut[..besoin], 1, besoin),
            InterleavedSlice::new_mut(&mut self.bloc, 1, BLOC),
        ) {
            (Ok(source), Ok(mut cible)) => self
                .conversion
                .process_into_buffer(&source, &mut cible, None)
                .is_ok(),
            _ => false,
        };
        if !converti {
            self.bloc.fill(0.0);
        }
        self.position = 0;
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::f64::consts::TAU;

    // Compte les accès à la mémoire dynamique du thread courant, pour vérifier
    // que les callbacks n'en font aucun.
    thread_local!(pub static ACCES_MEMOIRE: Cell<u64> = const { Cell::new(0) });
    struct Compteur;
    unsafe impl GlobalAlloc for Compteur {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let _ = ACCES_MEMOIRE.try_with(|c| c.set(c.get() + 1));
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            let _ = ACCES_MEMOIRE.try_with(|c| c.set(c.get() + 1));
            unsafe { System.dealloc(p, l) }
        }
    }
    #[global_allocator]
    static ALLOCATEUR: Compteur = Compteur;

    struct Simulation {
        entree: Entree,
        sortie: Sortie,
        mesures: Arc<Mesures>,
        frequence: f64,
        /// Vitesse réelle de l'horloge du micro (1.0 = parfaite).
        horloge: f64,
        temps_sortie: u64,
        prochain_micro: f64,
        phase: f64,
        acces_memoire: u64,
    }

    impl Simulation {
        fn new(frequence: u32, horloge: f64) -> Self {
            let mesures = Arc::new(Mesures::default());
            let (entree, sortie) = creer_pont(frequence, Arc::clone(&mesures)).unwrap();
            Self {
                entree,
                sortie,
                mesures,
                frequence: f64::from(frequence),
                horloge,
                temps_sortie: 0,
                prochain_micro: 0.004,
                phase: 0.0,
                acces_memoire: 0,
            }
        }

        /// Simule `secondes` avec un sinus de 440 Hz et des paquets de 10 ms, comme WASAPI.
        fn avancer(&mut self, secondes: f64, micro_actif: bool) -> Vec<f32> {
            let trames = (self.frequence / 100.0) as usize;
            let mut paquet = vec![0.0_f32; trames * 2];
            let mut tampon = [0.0_f32; 480 * 2];
            let mut resultat = Vec::new();
            for _ in 0..(secondes * 100.0) as usize {
                let maintenant = self.temps_sortie as f64 * 0.010;
                while self.prochain_micro <= maintenant {
                    self.prochain_micro += 0.010 / self.horloge;
                    if !micro_actif {
                        continue;
                    }
                    for trame in paquet.chunks_mut(2) {
                        trame.fill((self.phase.sin() * 0.5) as f32);
                        self.phase = (self.phase + TAU * 440.0 / self.frequence) % TAU;
                    }
                    let avant = ACCES_MEMOIRE.get();
                    self.entree.ecrire(&paquet, 2);
                    self.acces_memoire += ACCES_MEMOIRE.get() - avant;
                }
                let avant = ACCES_MEMOIRE.get();
                self.sortie.remplir(&mut tampon, 2);
                self.acces_memoire += ACCES_MEMOIRE.get() - avant;
                self.temps_sortie += 1;
                resultat.extend(tampon.chunks(2).map(|t| t[0]));
            }
            resultat
        }
    }

    /// Plus grand saut entre deux échantillons voisins : un clic le fait bondir.
    fn plus_grand_saut(son: &[f32]) -> f32 {
        son.windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0.0, f32::max)
    }

    fn frequence_mesuree(son: &[f32]) -> f64 {
        let passages = son.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count();
        passages as f64 * f64::from(FREQUENCE_INTERNE) / son.len() as f64
    }

    /// Dix minutes simulées, avec des horloges décalées et plusieurs fréquences de micro.
    #[test]
    fn dix_minutes_sans_coupure_malgre_la_derive() {
        for (frequence, horloge) in [
            (48_000, 1.0),
            (48_000, 1.0003),
            (48_000, 0.9997),
            (44_100, 1.0003),
            (96_000, 0.9997),
            (16_000, 1.0003),
        ] {
            let cas = format!("{frequence} Hz, horloge x{horloge}");
            let mut s = Simulation::new(frequence, horloge);
            s.avancer(1.0, true);
            let son = s.avancer(600.0, true);

            assert_eq!(s.mesures.coupures.load(Relaxed), 0, "coupures : {cas}");
            assert_eq!(s.mesures.sauts.load(Relaxed), 0, "sauts : {cas}");
            assert!(son.iter().all(|e| e.is_finite() && e.abs() <= 1.0));
            // Pente maximale d'un sinus 440 Hz d'amplitude 0,5 à 48 kHz : 0,0288.
            assert!(plus_grand_saut(&son) < 0.0295, "clic : {cas}");
            let mesuree = frequence_mesuree(&son);
            assert!((mesuree - 440.0).abs() < 0.5, "{mesuree} Hz : {cas}");
            let reserve = s.mesures.reserve_us.load(Relaxed);
            assert!((20_000..40_000).contains(&reserve), "{reserve} us : {cas}");
        }
    }

    #[test]
    fn aucune_allocation_dans_les_callbacks() {
        let mut s = Simulation::new(44_100, 1.0003);
        s.avancer(5.0, true);
        s.avancer(1.0, false);
        s.avancer(5.0, true);
        assert_eq!(s.acces_memoire, 0);
    }

    #[test]
    fn micro_muet_puis_reprise_sans_clic() {
        let mut s = Simulation::new(48_000, 1.0);
        let mut son = s.avancer(2.0, true);
        let pause = s.avancer(1.0, false);
        assert_eq!(pause.last(), Some(&0.0), "silence attendu");
        son.extend(pause);
        let reprise = s.avancer(2.0, true);
        assert!(reprise.iter().skip(48_000).any(|e| e.abs() > 0.4));
        son.extend(reprise);
        assert_eq!(s.mesures.coupures.load(Relaxed), 1);
        assert!(plus_grand_saut(&son) < 0.04, "{}", plus_grand_saut(&son));
    }

    #[test]
    fn sortie_en_retard_rattrape_sans_clic() {
        let mut s = Simulation::new(48_000, 1.0);
        let mut son = s.avancer(1.0, true);
        // La sortie ne lit rien pendant 0,8 s, puis repart.
        let retard: Vec<f32> = (0..38_400)
            .map(|i| ((s.phase + TAU * 440.0 * f64::from(i) / 48_000.0).sin() * 0.5) as f32)
            .collect();
        s.phase += TAU * 440.0 * 0.8;
        s.entree.ecrire(&retard, 1);
        son.extend(s.avancer(1.0, true));
        assert_eq!(s.mesures.sauts.load(Relaxed), 1);
        assert!(s.mesures.reserve_us.load(Relaxed) < 40_000);
        assert!(plus_grand_saut(&son) < 0.04, "{}", plus_grand_saut(&son));
    }

    #[test]
    fn file_pleine_ne_plante_pas() {
        let mut s = Simulation::new(48_000, 1.0);
        s.avancer(1.0, true);
        // Trois secondes de son dans une file d'une seconde.
        s.entree.ecrire(&vec![0.1_f32; 48_000 * 3], 1);
        s.avancer(1.0, true);
        assert_eq!(s.mesures.sauts.load(Relaxed), 1);
        assert_eq!(s.mesures.coupures.load(Relaxed), 0);
    }

    /// Un micro qui livre des paquets de 60 ms ne doit provoquer qu'une coupure au plus.
    #[test]
    fn gros_paquets_du_micro() {
        let mesures = Arc::new(Mesures::default());
        let (mut entree, mut sortie) = creer_pont(48_000, Arc::clone(&mesures)).unwrap();
        let mut tampon = [0.0_f32; 480];
        for i in 0..6_000 {
            if i % 6 == 0 {
                entree.ecrire(&[0.1_f32; 2_880], 1);
            }
            sortie.remplir(&mut tampon, 1);
        }
        assert!(mesures.coupures.load(Relaxed) <= 1);
        assert_eq!(mesures.sauts.load(Relaxed), 0);
    }

    #[test]
    fn valeurs_invalides_filtrees() {
        let mesures = Arc::new(Mesures::default());
        let (mut entree, mut sortie) = creer_pont(48_000, mesures).unwrap();
        entree.ecrire(&[f32::NAN, f32::INFINITY, 50.0, -50.0].repeat(2_000), 1);
        let mut tampon = [0.0_f32; 4_800];
        sortie.remplir(&mut tampon, 1);
        assert!(tampon.iter().all(|e| e.is_finite() && e.abs() <= 1.0));
    }
}
