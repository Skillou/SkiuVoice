import { useEffect, useRef, useState } from "react";
import { api, win, type Direct, type Etat } from "../api";
import { prefs } from "./prefs";

const PERIODE_MS = 66;

/** Suit l'état du moteur audio, et lui rend les préférences au démarrage. */
export function useMoteur() {
  const [etat, setEtat] = useState<Etat | null>(null);
  const [direct, setDirect] = useState<Direct | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const restaure = useRef(false);

  useEffect(() => {
    let fini = false;
    let timer = 0;
    let revision = -1;

    const tour = async () => {
      // Fenêtre réduite : rien à afficher, on laisse la machine tranquille.
      if (!document.hidden) {
        try {
          const d = await api.direct();
          if (fini) return;
          if (d.revision !== revision) {
            const e = await api.etat();
            if (fini) return;
            revision = e.revision;
            setEtat(e);
            if (!restaure.current && e.micros.length > 0) {
              restaure.current = true;
              const voulu = prefs.micro();
              if (voulu && voulu !== e.micro && e.micros.some((m) => m.id === voulu)) api.choisirMicro(voulu);
            }
          }
          setDirect(d);
          setErreur(null);
        } catch (e) {
          if (!fini) setErreur(String(e));
        }
      }
      if (!fini) timer = window.setTimeout(tour, PERIODE_MS);
    };

    api.volume(prefs.volume());
    api.volumeCasque(prefs.volumeCasque());
    if (prefs.voix()) api.voix(true);
    if (prefs.superposer()) api.superposer(true);
    if (prefs.egaliser()) api.egaliser(true);
    if (prefs.premierPlan()) win.premierPlan(true);
    tour();
    return () => {
      fini = true;
      window.clearTimeout(timer);
    };
  }, []);

  return { etat, direct, erreur };
}
