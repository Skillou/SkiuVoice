export type Theme = "auto" | "light" | "dark";

const read = (key: string) => localStorage.getItem(key);
const VOLUME_DEFAUT = 50;
const lireVolume = (texte: string | null) => {
  const v = Number(texte ?? VOLUME_DEFAUT);
  return v >= 0 && v <= 100 ? v : VOLUME_DEFAUT;
};

const lireOui = (key: string) => read(key) === "oui";
const ecrireOui = (key: string) => (v: boolean) => localStorage.setItem(key, v ? "oui" : "non");

/** Préférences gardées d'un lancement à l'autre. */
export const prefs = {
  theme: (): Theme => {
    const t = read("theme");
    return t === "light" || t === "dark" ? t : "auto";
  },
  setTheme: (t: Theme) => localStorage.setItem("theme", t),
  volume: () => lireVolume(read("volume")),
  setVolume: (v: number) => localStorage.setItem("volume", String(v)),
  /** Tant qu'il n'a pas été réglé, suit celui des autres. */
  volumeCasque: () => lireVolume(read("volumeCasque") ?? read("volume")),
  setVolumeCasque: (v: number) => localStorage.setItem("volumeCasque", String(v)),
  /** Coupée par défaut : seuls les sons sont envoyés. */
  voix: () => lireOui("voix"),
  setVoix: ecrireOui("voix"),
  superposer: () => lireOui("superposer"),
  setSuperposer: ecrireOui("superposer"),
  egaliser: () => lireOui("egaliser"),
  setEgaliser: ecrireOui("egaliser"),
  premierPlan: () => lireOui("premierPlan"),
  setPremierPlan: ecrireOui("premierPlan"),
  /** Activée par défaut. */
  majAuto: () => read("majAuto") !== "non",
  setMajAuto: ecrireOui("majAuto"),
  micro: () => read("micro"),
  setMicro: (id: string) => localStorage.setItem("micro", id),
};

export const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

export function applyTheme(theme: Theme) {
  const dark = theme === "dark" || (theme === "auto" && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}
