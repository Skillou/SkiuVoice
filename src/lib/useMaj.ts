import { getVersion } from "@tauri-apps/api/app";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useRef, useState } from "react";
import { prefs } from "./prefs";

const PERIODE_MS = 6 * 60 * 60 * 1000;
/** Pour ne pas ralentir le démarrage. */
const PREMIER_DELAI_MS = 4000;
const DELAI_RESEAU_MS = 20_000;

type Etape = "repos" | "verification" | "aJour" | "disponible" | "telechargement" | "installation" | "erreur";

function expliquer(e: unknown): string {
  const s = String(e);
  // Du plus précis au plus général : « request » apparaît aussi dans les erreurs 404.
  if (/signature/i.test(s)) return "Signature invalide : installation refusée par sécurité.";
  if (/404|not found|valid release json/i.test(s)) return "Aucune mise à jour publiée pour l'instant.";
  if (/network|dns|connect|timed? ?out|request|sending/i.test(s)) return "Serveur injoignable. Vérifie ta connexion Internet.";
  return s;
}

/** Cherche et installe les nouvelles versions publiées sur GitHub. */
export function useMaj() {
  const [etape, setEtape] = useState<Etape>("repos");
  const [version, setVersion] = useState("");
  const [nouvelle, setNouvelle] = useState<Update | null>(null);
  /** De 0 à 1, ou `null` si la taille est inconnue. */
  const [avance, setAvance] = useState<number | null>(null);
  const [erreur, setErreur] = useState("");
  const [cachee, setCachee] = useState(false);
  const [auto, setAutoState] = useState(prefs.majAuto);
  const enCours = useRef(false);

  /** `discret` : une recherche automatique qui échoue ne dérange pas l'utilisateur. */
  const verifier = useCallback(async (discret = false) => {
    if (enCours.current) return;
    enCours.current = true;
    if (!discret) setEtape("verification");
    try {
      const trouvee = await check({ timeout: DELAI_RESEAU_MS });
      setNouvelle(trouvee);
      setEtape(trouvee ? "disponible" : "aJour");
      if (!discret) setCachee(false);
    } catch (e) {
      console.error("mise à jour", e);
      if (!discret) {
        setErreur(expliquer(e));
        setEtape("erreur");
      }
    } finally {
      enCours.current = false;
    }
  }, []);

  const installer = useCallback(async () => {
    if (enCours.current || !nouvelle) return;
    enCours.current = true;
    setEtape("telechargement");
    setAvance(null);
    try {
      let total = 0;
      let recu = 0;
      await nouvelle.download((e) => {
        if (e.event === "Started") total = e.data.contentLength ?? 0;
        else if (e.event === "Progress") {
          recu += e.data.chunkLength;
          if (total > 0) setAvance(Math.min(1, recu / total));
        }
      });
      setEtape("installation");
      // L'installateur ferme l'application, puis la relance.
      await nouvelle.install();
    } catch (e) {
      console.error("mise à jour", e);
      setErreur(expliquer(e));
      setEtape("erreur");
    } finally {
      enCours.current = false;
    }
  }, [nouvelle]);

  useEffect(() => {
    getVersion().then(setVersion, console.error);
  }, []);

  useEffect(() => {
    if (!auto) return;
    const premier = window.setTimeout(() => verifier(true), PREMIER_DELAI_MS);
    const suivants = window.setInterval(() => verifier(true), PERIODE_MS);
    return () => {
      window.clearTimeout(premier);
      window.clearInterval(suivants);
    };
  }, [auto, verifier]);

  const setAuto = useCallback((v: boolean) => {
    prefs.setMajAuto(v);
    setAutoState(v);
  }, []);
  const plusTard = useCallback(() => setCachee(true), []);

  const occupe = etape === "verification" || etape === "telechargement" || etape === "installation";
  const details: Partial<Record<Etape, string>> = {
    verification: "Recherche en cours…",
    aJour: "Tu as la dernière version.",
    disponible: `La version ${nouvelle?.version} est disponible.`,
    telechargement: "Téléchargement…",
    installation: "Installation…",
    erreur,
  };
  const texte = [version && `Version ${version}.`, details[etape]].filter(Boolean).join(" ");

  return { etape, nouvelle, avance, erreur, cachee, occupe, texte, verifier, installer, plusTard, setAuto };
}

export type Maj = ReturnType<typeof useMaj>;
