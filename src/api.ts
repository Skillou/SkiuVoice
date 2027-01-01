import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Ce que l'utilisateur règle pour un son (`Reglage` dans bibliotheque.rs). */
export interface Reglage {
  /** Nom choisi, sinon celui du fichier. */
  nom: string | null;
  /** 1 : volume d'origine. */
  volume: number;
  boucle: boolean;
  favori: boolean;
  /** Rang dans la palette, sinon selon la place du pad. */
  couleur: number | null;
  /** Partie jouée, en secondes. */
  debut: number;
  fin: number | null;
}

export interface Raccourci {
  ctrl: boolean;
  alt: boolean;
  maj: boolean;
  /** Code de touche virtuelle de Windows. */
  touche: number;
  nom: string;
}

export interface Son extends Reglage {
  /** Chemin complet : identifie le son. */
  fichier: string;
  nomFichier: string;
  /** Durée du fichier entier. */
  secondes: number;
  raccourci: Raccourci | null;
  raccourciRefuse: boolean;
}

export const nomDe = (son: Son) => son.nom ?? son.nomFichier;

export const reglageDe = ({ nom, volume, boucle, favori, couleur, debut, fin }: Son): Reglage => ({ nom, volume, boucle, favori, couleur, debut, fin });

export const texteRaccourci = (r: Raccourci) => [r.ctrl && "Ctrl", r.alt && "Alt", r.maj && "Maj", r.nom].filter(Boolean).join(" + ");

/** Ce qui change rarement (`VueEtat` dans commands.rs). */
export interface Etat {
  revision: number;
  connexion: "enCours" | "active" | "cableAbsent" | "panne";
  panne: string | null;
  /** Le micro est-il envoyé avec les sons ? */
  voix: boolean;
  micros: { id: string; nom: string }[];
  micro: string | null;
  cable: string | null;
  /** Qui entend les sons, d'après les réglages de Voicemeeter. */
  routage: "inconnu" | "ferme" | "muet" | "double" | "bon";
  etapes: string[];
  casque: string | null;
  casqueErreur: string | null;
  sons: Son[];
  pause: boolean;
  chargement: boolean;
  erreurs: string[];
  /** Sons de la liste dont le fichier n'a pas pu être chargé. */
  illisibles: string[];
  raccourcisPris: number[];
  formats: string[];
}

/** Ce qui bouge en permanence (`VueDirect` dans commands.rs). */
export interface Direct {
  revision: number;
  niveau: number;
  lectures: (number | null)[];
  coupures: number;
  sauts: number;
  pertes: number;
  reserveMs: number;
}

/** Une action perdue n'a pas de conséquence durable : on la note sans gêner l'utilisateur. */
const send = (cmd: string, args?: Record<string, unknown>) => {
  invoke(cmd, args).catch((e) => console.error(cmd, e));
};

export const api = {
  etat: () => invoke<Etat>("etat"),
  direct: () => invoke<Direct>("direct"),
  jouer: (son: number) => send("jouer", { son }),
  toutArreter: () => send("tout_arreter"),
  /** Ce que les autres entendent, de 0 à 100. */
  volume: (v: number) => send("volume", { valeur: v / 100 }),
  /** Ce que toi tu entends, de 0 à 100. */
  volumeCasque: (v: number) => send("volume_casque", { valeur: v / 100 }),
  /** Joue un son dans ton casque seulement. */
  ecouter: (fichier: string) => send("ecouter", { fichier }),
  pause: () => send("pause"),
  superposer: (active: boolean) => send("superposer", { active }),
  egaliser: (active: boolean) => send("egaliser", { active }),
  reglerSon: (fichier: string, reglage: Reglage) => send("regler_son", { fichier, reglage }),
  /** Échoue avec un message à afficher si le raccourci est refusé. */
  definirRaccourci: (fichier: string, raccourci: Raccourci | null) => invoke<void>("definir_raccourci", { fichier, raccourci }),
  /** Échange avec le son qui occupe ce rang (0 pour Alt+1). */
  placer: (fichier: string, rang: number) => send("placer", { fichier, rang }),
  /** Enlève le son de la liste, sans toucher au fichier. */
  retirer: (fichier: string) => send("retirer", { fichier }),
  retirerIllisibles: () => send("retirer_illisibles"),
  masquerErreurs: () => send("masquer_erreurs"),
  montrer: (fichier: string) => send("montrer", { fichier }),
  voix: (active: boolean) => send("voix", { active }),
  choisirMicro: (id: string) => send("choisir_micro", { id }),
  reglerVoicemeeter: () => send("regler_voicemeeter"),
  recharger: () => send("recharger"),
  ajouter: () => send("ajouter"),
  /** Fichiers déposés sur la fenêtre ; `onOver` indique si un fichier la survole. */
  onFileDrop: (onOver: (over: boolean) => void) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      onOver(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop" && payload.paths.length > 0) send("importer", { fichiers: payload.paths });
    }),
};

export const win = {
  premierPlan: (actif: boolean) => getCurrentWindow().setAlwaysOnTop(actif).catch(console.error),
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
};
