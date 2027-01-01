import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Son {
  nom: string;
  /** Nom du fichier : identifie le son. */
  fichier: string;
  secondes: number;
  /** 1 : volume d'origine. */
  volume: number;
}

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
  chargement: boolean;
  erreurs: string[];
  raccourcisPris: number[];
  dossier: string;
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
  /** En pourcentage du volume d'origine. */
  volumeSon: (fichier: string, v: number) => send("volume_son", { fichier, valeur: v / 100 }),
  /** Échange avec le son qui occupe ce rang (0 pour Alt+1). */
  placer: (fichier: string, rang: number) => send("placer", { fichier, rang }),
  /** Met le fichier à la Corbeille. */
  supprimer: (fichier: string) => send("supprimer", { fichier }),
  voix: (active: boolean) => send("voix", { active }),
  choisirMicro: (id: string) => send("choisir_micro", { id }),
  reglerVoicemeeter: () => send("regler_voicemeeter"),
  recharger: () => send("recharger"),
  ajouter: () => send("ajouter"),
  ouvrirDossier: () => send("ouvrir_dossier"),
  /** Fichiers déposés sur la fenêtre ; `onOver` indique si un fichier la survole. */
  onFileDrop: (onOver: (over: boolean) => void) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      onOver(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop" && payload.paths.length > 0) send("importer", { fichiers: payload.paths });
    }),
};

export const win = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
};
