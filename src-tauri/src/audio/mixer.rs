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

#[derive(Clone, Copy)]
pub enum Ordre {
    /// Joue un son depuis le début, à la place de celui en cours.
    Jouer(usize),
    ToutArreter,
    /// De 0 à 1.
    Volume(f32),
}

#[derive(Clone, Copy)]
struct Lecture {
    son: usize,
    position: usize,
}

pub struct Mixeur {
    ordres: Consumer<Ordre>,
    sons: Banque,
    /// Un seul son à la fois.
    lecture: Option<Lecture>,
    /// Volume appliqué, qui rejoint doucement `volume_vise()`.
    volume: f32,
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
            lecture: None,
            volume,
            volume_general: volume,
            queue: 0.0,
            publier,
        },
    )
}

impl Mixeur {
    /// Ajoute le son en cours à ce que contient déjà le tampon.
    pub fn ajouter(&mut self, tampon: &mut [f32], canaux: usize) {
        while let Ok(ordre) = self.ordres.pop() {
            self.executer(ordre);
        }
        if self.queue != 0.0 || self.lecture.is_some() {
            let vise = self.volume_vise();
            for trame in tampon.chunks_mut(canaux.max(1)) {
                let son = self.suivant(vise);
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
                    .lecture
                    .filter(|l| l.son == i)
                    .map_or(0, |l| l.position);
                son.joues.store(joues as u32, Relaxed);
            }
        }
    }

    fn executer(&mut self, ordre: Ordre) {
        match ordre {
            Ordre::Jouer(son) => {
                if son < self.sons.len() {
                    self.interrompre();
                    self.lecture = Some(Lecture { son, position: 0 });
                    self.volume = self.volume_vise();
                }
            }
            Ordre::ToutArreter => self.interrompre(),
            Ordre::Volume(v) => self.volume_general = v,
        }
    }

    /// Volume général, multiplié par celui du son en cours.
    fn volume_vise(&self) -> f32 {
        let propre = self.lecture.map_or(1.0, |l| self.sons[l.son].volume());
        self.volume_general * propre
    }

    /// Arrête le son en cours ; son dernier échantillon s'éteint doucement.
    fn interrompre(&mut self) {
        if let Some(lecture) = self.lecture.take() {
            let joue = lecture
                .position
                .checked_sub(1)
                .and_then(|p| self.sons[lecture.son].echantillons.get(p));
            self.queue += joue.copied().unwrap_or(0.0) * self.volume;
        }
    }

    fn suivant(&mut self, volume_vise: f32) -> f32 {
        self.queue *= EXTINCTION;
        if self.queue.abs() < 1e-6 {
            self.queue = 0.0;
        }
        let Some(lecture) = &mut self.lecture else {
            return self.queue;
        };
        self.volume += (volume_vise - self.volume) * LISSAGE_VOLUME;
        match self.sons[lecture.son].echantillons.get(lecture.position) {
            Some(e) => {
                lecture.position += 1;
                e * self.volume + self.queue
            }
            None => {
                self.interrompre();
                self.queue
            }
        }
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
                .map(|&(valeur, taille)| {
                    Arc::new(Son::new(String::new(), String::new(), vec![valeur; taille]))
                })
                .collect(),
        )
    }

    #[test]
    fn melange_a_la_voix_puis_se_termine() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.6, 100)]), 0.5, true);
        ordres.push(Ordre::Jouer(0)).unwrap();
        ordres.push(Ordre::Jouer(99)).unwrap();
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
        ordres.push(Ordre::Jouer(0)).unwrap();
        mixeur.ajouter(&mut [0.0; 1_000], 1);
        ordres.push(Ordre::Jouer(1)).unwrap();
        let mut tampon = [0.0_f32; 2_000];
        mixeur.ajouter(&mut tampon, 1);
        assert_eq!(mixeur.sons[0].progression(), None);
        assert!(mixeur.sons[1].progression().is_some());
        assert!((tampon[1_999] - 0.3).abs() < 1e-4, "{}", tampon[1_999]);
    }

    #[test]
    fn arret_et_volume_sans_clic_ni_allocation() {
        let (mut ordres, mut mixeur) = creer_mixeur(banque(&[(0.8, 48_000)]), 1.0, true);
        ordres.push(Ordre::Jouer(0)).unwrap();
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
        ordres.push(Ordre::Jouer(0)).unwrap();
        let mut tampon = [0.9_f32; 100];
        mixeur.ajouter(&mut tampon, 1);
        assert!(tampon.iter().all(|e| *e <= 1.0));
    }
}
