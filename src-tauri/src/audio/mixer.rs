//! Lecture des sons du soundboard dans les callbacks audio.
//!
//! `Mixeur::ajouter` tourne dans un callback : pas d'allocation, pas de verrou.

use std::sync::atomic::Ordering::Relaxed;

use rtrb::{Consumer, Producer, RingBuffer};

use super::sounds::Banque;

/// Extinction du dernier échantillon lorsqu'un son est interrompu (évite un clic).
const EXTINCTION: f32 = 0.98;
/// Vitesse de rapprochement vers le volume demandé (environ 5 ms).
const LISSAGE_VOLUME: f32 = 0.004;
/// Ordres en attente entre deux appels du callback.
const FILE_ORDRES: usize = 64;
/// Sons joués en même temps, au maximum. Au-delà, le plus ancien s'arrête.
const LECTURES_MAX: usize = 8;

#[derive(Clone, Copy)]
pub enum Ordre {
    /// Joue un son depuis le début, et met fin à la pause.
    Jouer {
        son: usize,
        /// Garde les sons en cours au lieu de les remplacer.
        superposer: bool,
    },
    Arreter(usize),
    ToutArreter,
    Pause(bool),
    /// De 0 à 1.
    Volume(f32),
}

#[derive(Clone, Copy)]
struct Lecture {
    son: usize,
    position: usize,
    /// Volume appliqué, qui rejoint doucement le volume demandé.
    volume: f32,
}

pub struct Mixeur {
    ordres: Consumer<Ordre>,
    sons: Banque,
    /// Capacité réservée d'avance : ne doit jamais dépasser `LECTURES_MAX`.
    lectures: Vec<Lecture>,
    pause: bool,
    volume_general: f32,
    queue: f32,
    /// Indique l'avancement des sons à l'interface.
    publier: bool,
}

/// `publier` : un seul mixeur par banque doit indiquer l'avancement des sons.
pub fn creer_mixeur(sons: Banque, volume: f32, publier: bool) -> (Producer<Ordre>, Mixeur) {
    let (envoi, ordres) = RingBuffer::new(FILE_ORDRES);
    (
        envoi,
        Mixeur {
            ordres,
            sons,
            lectures: Vec::with_capacity(LECTURES_MAX),
            pause: false,
            volume_general: volume,
            queue: 0.0,
            publier,
        },
    )
}

impl Mixeur {
    /// Ajoute les sons en cours à ce que contient déjà le tampon.
    pub fn ajouter(&mut self, tampon: &mut [f32], canaux: usize) {
        while let Ok(ordre) = self.ordres.pop() {
            self.executer(ordre);
        }
        if self.queue != 0.0 || (!self.pause && !self.lectures.is_empty()) {
            for trame in tampon.chunks_mut(canaux.max(1)) {
                let son = self.suivant();
                for e in trame {
                    *e = (*e + son).clamp(-1.0, 1.0);
                }
            }
        }
        self.publier_avancement();
    }

    fn publier_avancement(&self) {
        if self.publier {
            for (i, son) in self.sons.iter().enumerate() {
                let joues = self
                    .lectures
                    .iter()
                    .find(|l| l.son == i)
                    // Jamais 0, qui veut dire arrêté.
                    .map_or(0, |l| l.position.saturating_sub(son.debut()).max(1));
                son.joues.store(joues as u32, Relaxed);
            }
        }
    }

    fn executer(&mut self, ordre: Ordre) {
        match ordre {
            Ordre::Jouer { son, superposer } => {
                if son >= self.sons.len() {
                    return;
                }
                if superposer {
                    self.arreter(son);
                    if self.lectures.len() == LECTURES_MAX {
                        self.interrompre(0);
                    }
                } else {
                    self.tout_arreter();
                }
                self.pause = false;
                let lecture = self.depuis_le_debut(son);
                self.lectures.push(lecture);
            }
            Ordre::Arreter(son) => self.arreter(son),
            Ordre::ToutArreter => {
                self.tout_arreter();
                self.pause = false;
            }
            Ordre::Pause(pause) => {
                if pause && !self.pause {
                    for i in 0..self.lectures.len() {
                        self.queue += self.dernier(self.lectures[i]);
                        // La reprise se fera en douceur.
                        self.lectures[i].volume = 0.0;
                    }
                }
                self.pause = pause;
            }
            Ordre::Volume(v) => self.volume_general = v,
        }
    }

    fn depuis_le_debut(&self, son: usize) -> Lecture {
        let (debut, volume) = (self.sons[son].debut(), self.sons[son].volume());
        Lecture {
            son,
            position: debut,
            // Un son coupé au milieu commence sur une valeur quelconque : on évite un clic.
            volume: if debut == 0 {
                self.volume_general * volume
            } else {
                0.0
            },
        }
    }

    fn arreter(&mut self, son: usize) {
        if let Some(i) = self.lectures.iter().position(|l| l.son == son) {
            self.interrompre(i);
        }
    }

    fn tout_arreter(&mut self) {
        while !self.lectures.is_empty() {
            self.interrompre(0);
        }
    }

    /// Arrête une lecture ; son dernier échantillon s'éteint doucement.
    fn interrompre(&mut self, i: usize) {
        let lecture = self.lectures.remove(i);
        self.queue += self.dernier(lecture);
    }

    /// Dernier échantillon joué.
    fn dernier(&self, lecture: Lecture) -> f32 {
        let e = lecture
            .position
            .checked_sub(1)
            .and_then(|p| self.sons[lecture.son].echantillons.get(p));
        e.copied().unwrap_or(0.0) * lecture.volume
    }

    fn suivant(&mut self) -> f32 {
        self.queue *= EXTINCTION;
        if self.queue.abs() < 1e-6 {
            self.queue = 0.0;
        }
        if self.pause {
            return self.queue;
        }
        let mut total = 0.0;
        let mut i = 0;
        while i < self.lectures.len() {
            let lecture = self.lectures[i];
            let n = lecture.son;
            if lecture.position >= self.sons[n].fin() {
                if !self.sons[n].boucle() {
                    self.interrompre(i);
                    continue;
                }
                self.queue += self.dernier(lecture);
                self.lectures[i] = self.depuis_le_debut(n);
            }
            let (son, lecture) = (&self.sons[n], &mut self.lectures[i]);
            lecture.volume +=
                (self.volume_general * son.volume() - lecture.volume) * LISSAGE_VOLUME;
            let e = son.echantillons.get(lecture.position).copied();
            total += e.unwrap_or(0.0) * lecture.volume;
            lecture.position += 1;
            i += 1;
        }
        total + self.queue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::buffers::tests::ACCES_MEMOIRE;
    use crate::audio::sounds::Son;
    use std::sync::Arc;

    fn banque(sons: &[(f32, usize)]) -> Banque {
        Arc::new(
            sons.iter()
                .map(|&(valeur, taille)| Arc::new(Son::new(String::new(), vec![valeur; taille])))
                .collect(),
        )
    }

    fn jouer(son: usize) -> Ordre {
        Ordre::Jouer {
            son,
            superposer: false,
        }
    }

    #[test]
    fn superpose_sans_allocation_et_arrete_un_seul_son() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.05, 9_000); 10]), 1.0, true);
        for son in 0..10 {
            let superposer = true;
            ordres.push(Ordre::Jouer { son, superposer }).unwrap();
        }
        let mut tampon = vec![0.0_f32; 2_000];
        let avant = ACCES_MEMOIRE.get();
        mixeur.ajouter(&mut tampon, 1);
        assert_eq!(ACCES_MEMOIRE.get(), avant);
        // Les deux plus anciens ont cédé leur place.
        assert!((tampon[1_999] - 0.4).abs() < 1e-3, "{}", tampon[1_999]);
        assert_eq!(mixeur.sons[1].progression(), None);

        ordres.push(Ordre::Arreter(5)).unwrap();
        mixeur.ajouter(&mut [0.0; 10], 1);
        assert_eq!(mixeur.sons[5].progression(), None);
        assert!(mixeur.sons[6].progression().is_some());
    }

    #[test]
    fn la_pause_garde_la_position() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.5, 10_000)]), 1.0, true);
        ordres.push(jouer(0)).unwrap();
        mixeur.ajouter(&mut [0.0; 1_000], 1);
        ordres.push(Ordre::Pause(true)).unwrap();
        mixeur.ajouter(&mut [0.0; 3_000], 1);
        let mut tampon = [0.0_f32; 1_000];
        mixeur.ajouter(&mut tampon, 1);
        assert_eq!(tampon, [0.0; 1_000]);
        assert_eq!(mixeur.sons[0].progression(), Some(0.1));
        ordres.push(Ordre::Pause(false)).unwrap();
        mixeur.ajouter(&mut [0.0; 1_000], 1);
        assert_eq!(mixeur.sons[0].progression(), Some(0.2));
    }

    #[test]
    fn joue_la_partie_choisie_en_boucle() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.5, 48_000)]), 1.0, true);
        mixeur.sons[0].definir_partie(0.5, Some(0.6), true);
        ordres.push(jouer(0)).unwrap();
        // 4 800 échantillons par tour.
        mixeur.ajouter(&mut [0.0; 12_000], 1);
        assert_eq!(mixeur.sons[0].progression(), Some(0.5));
        mixeur.sons[0].definir_partie(0.5, Some(0.6), false);
        mixeur.ajouter(&mut [0.0; 4_000], 1);
        assert_eq!(mixeur.sons[0].progression(), None);
    }

    #[test]
    fn melange_a_la_voix_puis_se_termine() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.6, 100)]), 0.5, true);
        ordres.push(jouer(0)).unwrap();
        ordres.push(jouer(99)).unwrap();
        let mut tampon = [0.1_f32; 200];
        mixeur.ajouter(&mut tampon, 2);
        assert!(tampon.iter().all(|e| (e - 0.4).abs() < 1e-5));

        assert_eq!(mixeur.sons[0].progression(), Some(1.0));

        mixeur.ajouter(&mut [0.0; 4_000], 2);
        assert_eq!(mixeur.sons[0].progression(), None);
        let mut tampon = [0.1_f32; 200];
        mixeur.ajouter(&mut tampon, 2);
        assert_eq!(tampon, [0.1; 200], "la voix doit rester intacte");
    }

    #[test]
    fn un_son_remplace_l_autre_avec_son_propre_volume() {
        let (mut ordres, mut mixeur) =
            creer_mixeur(banque(&[(0.4, 9_000), (0.2, 9_000)]), 1.0, true);
        mixeur.sons[1].definir_volume(1.5);
        ordres.push(jouer(0)).unwrap();
        mixeur.ajouter(&mut [0.0; 1_000], 1);
        ordres.push(jouer(1)).unwrap();
        let mut tampon = [0.0_f32; 2_000];
        mixeur.ajouter(&mut tampon, 1);
        assert_eq!(mixeur.sons[0].progression(), None);
        assert!(mixeur.sons[1].progression().is_some());
        assert!((tampon[1_999] - 0.3).abs() < 1e-4, "{}", tampon[1_999]);
    }

    #[test]
    fn arret_et_volume_sans_clic_ni_allocation() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.8, 48_000)]), 1.0, true);
        ordres.push(jouer(0)).unwrap();
        let mut son = vec![0.0_f32; 6_000];
        let avant = ACCES_MEMOIRE.get();
        mixeur.ajouter(&mut son[..1_000], 1);
        ordres.push(Ordre::Volume(0.5)).unwrap();
        mixeur.ajouter(&mut son[1_000..3_000], 1);
        ordres.push(Ordre::ToutArreter).unwrap();
        mixeur.ajouter(&mut son[3_000..], 1);
        assert_eq!(ACCES_MEMOIRE.get(), avant);

        let saut = son
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0.0, f32::max);
        assert!(saut < 0.02, "{saut}");
        assert!((son[2_999] - 0.4).abs() < 0.01);
        assert_eq!(son.last(), Some(&0.0));
    }

    #[test]
    fn ne_depasse_jamais_le_maximum() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.9, 100)]), 1.0, true);
        mixeur.sons[0].definir_volume(2.0);
        ordres.push(jouer(0)).unwrap();
        let mut tampon = [0.9_f32; 100];
        mixeur.ajouter(&mut tampon, 1);
        assert!(tampon.iter().all(|e| *e <= 1.0));
    }
}
