import { ArrowLeft, Headphones, Minus, Pause, Play, Plus, RefreshCw, Settings2, Square, TriangleAlert, Users, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, win, type Etat } from "./api";
import { MajNotice } from "./components/MajNotice";
import { Slider } from "./components/Slider";
import { applyTheme, darkQuery, prefs, type Theme } from "./lib/prefs";
import { useMaj } from "./lib/useMaj";
import { useMoteur } from "./lib/useMoteur";
import { PadsPage } from "./pages/PadsPage";
import { SettingsPage } from "./pages/SettingsPage";

/** Réglages de Voicemeeter qui empêchent d'être bien entendu. */
const ROUTAGES: Partial<Record<Etat["routage"], { titre: string; detail: string; bouton?: string }>> = {
  ferme: { titre: "Voicemeeter est fermé", detail: "Ouvre-le pour que les autres entendent tes sons." },
  muet: {
    titre: "Les autres n'entendent pas tes sons",
    detail: "Dans Voicemeeter, l'entrée qui reçoit tes sons n'est pas envoyée vers B1. Le bouton active B1 et coupe A1, A2 et A3 sur cette entrée seulement.",
    bouton: "Régler Voicemeeter",
  },
  double: {
    titre: "Tu entends chaque son en double",
    detail: "Voicemeeter renvoie aussi tes sons dans ton casque. Le bouton coupe A1, A2 et A3 sur l'entrée qui les reçoit.",
    bouton: "Régler Voicemeeter",
  },
};

const STATUTS: Record<Etat["connexion"], { lampe: string; titre: string }> = {
  enCours: { lampe: "wait", titre: "Connexion…" },
  active: { lampe: "ok", titre: "En marche" },
  cableAbsent: { lampe: "bad", titre: "Câble virtuel absent" },
  panne: { lampe: "bad", titre: "Reconnexion…" },
};

export function App() {
  const { etat, direct, erreur } = useMoteur();
  const maj = useMaj();
  const [reglages, setReglages] = useState(false);
  const [volume, setVolumeState] = useState(prefs.volume);
  const [volumeCasque, setVolumeCasqueState] = useState(prefs.volumeCasque);
  const [theme, setThemeState] = useState<Theme>(prefs.theme);
  const [dropping, setDropping] = useState(false);

  const setVolume = useCallback((v: number) => {
    setVolumeState(v);
    prefs.setVolume(v);
    api.volume(v);
  }, []);
  const setVolumeCasque = useCallback((v: number) => {
    setVolumeCasqueState(v);
    prefs.setVolumeCasque(v);
    api.volumeCasque(v);
  }, []);
  const setVoix = useCallback((v: boolean) => {
    prefs.setVoix(v);
    api.voix(v);
  }, []);
  const setMicro = useCallback((id: string) => {
    prefs.setMicro(id);
    api.choisirMicro(id);
  }, []);
  const setTheme = useCallback((t: Theme) => {
    setThemeState(t);
    prefs.setTheme(t);
  }, []);

  useEffect(() => {
    const apply = () => applyTheme(theme);
    apply();
    darkQuery.addEventListener("change", apply);
    return () => darkQuery.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    const off = api.onFileDrop(setDropping);
    return () => {
      off.then((f) => f());
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setReglages(false);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const routage = etat?.connexion === "active" ? ROUTAGES[etat.routage] : undefined;
  const statut = etat && STATUTS[etat.connexion];
  // Pendant un rechargement, les avancements peuvent déjà correspondre à la nouvelle liste.
  const lectures = etat && direct && direct.revision === etat.revision ? direct.lectures : [];
  const enLecture = lectures.some((l) => l !== null);

  return (
    <div className="shell">
      <header className="titlebar" data-tauri-drag-region>
        <strong data-tauri-drag-region>SkiuVoice</strong>
        {etat && statut && (
          <span className="statut" title={etat.cable ?? undefined} data-tauri-drag-region>
            <i className={statut.lampe} />
            {statut.titre}
            {etat.connexion === "active" && (etat.voix ? ", sons et voix" : ", sons seulement")}
          </span>
        )}
        <div className="wincontrols">
          <button onClick={win.minimize} aria-label="Réduire"><Minus size={15} /></button>
          <button onClick={win.toggleMaximize} aria-label="Agrandir"><Square size={12} /></button>
          <button className="close" onClick={win.close} aria-label="Fermer"><X size={15} /></button>
        </div>
      </header>

      {!etat || !direct ? (
        <div className="boot">{erreur && `Erreur de démarrage : ${erreur}`}</div>
      ) : (
        <>
          <main>
            <MajNotice maj={maj} />
            {etat.connexion === "panne" && (
              <div className="notice bad" role="alert">
                <TriangleAlert size={18} />
                <div>
                  <strong>Le son est coupé</strong>
                  <p>{etat.panne}. Nouvel essai toutes les 2 secondes.</p>
                </div>
              </div>
            )}
            {etat.connexion === "cableAbsent" && (
              <div className="notice bad" role="alert">
                <TriangleAlert size={18} />
                <div>
                  <strong>Ni Voicemeeter ni VB-CABLE n'ont été trouvés</strong>
                  <p>
                    Si Voicemeeter est installé, vérifie que « Voicemeeter Input » est activé dans les paramètres de son de Windows. Sinon, installe
                    VB-CABLE depuis vb-audio.com/Cable (clic droit sur l'installateur, « Exécuter en tant qu'administrateur »), puis redémarre le PC.
                  </p>
                </div>
              </div>
            )}
            {routage && (
              <div className="notice warn" role="alert">
                <TriangleAlert size={18} />
                <div>
                  <strong>{routage.titre}</strong>
                  <p>{routage.detail}</p>
                </div>
                {routage.bouton && <button className="btn" onClick={api.reglerVoicemeeter}>{routage.bouton}</button>}
              </div>
            )}
            {reglages ? (
              <SettingsPage etat={etat} direct={direct} theme={theme} setTheme={setTheme} setVoix={setVoix} setMicro={setMicro} maj={maj} />
            ) : (
              <PadsPage etat={etat} lectures={lectures} />
            )}
          </main>

          <footer className="deck">
            <button className="btn icon" onClick={api.pause} disabled={!enLecture} title={etat.pause ? "Reprendre" : "Pause"} aria-label={etat.pause ? "Reprendre" : "Pause"}>
              {etat.pause ? <Play size={18} fill="currentColor" /> : <Pause size={18} fill="currentColor" />}
            </button>
            <button className={`stop${enLecture ? " on" : ""}`} onClick={api.toutArreter} title="Alt+0">
              <Square size={15} fill="currentColor" /> Arrêter
            </button>
            <div className="volumes">
              <div className="volume" title="Volume envoyé dans le jeu et sur Discord">
                <Users size={18} /><span>Les autres</span>
                <Slider value={volume} min={0} max={100} onChange={setVolume} label="Volume pour les autres" />
                <output>{volume}</output>
              </div>
              <div className="volume" title="Volume dans ton casque, sans effet pour les autres">
                <Headphones size={18} /><span>Moi</span>
                <Slider value={volumeCasque} min={0} max={100} onChange={setVolumeCasque} label="Volume pour moi" />
                <output>{volumeCasque}</output>
              </div>
            </div>
            <div className="deck-actions">
              <button className="btn icon" onClick={api.recharger} disabled={etat.chargement} title="Relire tous les fichiers" aria-label="Recharger les sons">
                <RefreshCw size={18} className={etat.chargement ? "spin" : ""} />
              </button>
              <button className="btn" onClick={api.ajouter}><Plus size={18} /> Ajouter</button>
              <button className="btn regler" onClick={() => setReglages(!reglages)}>
                {reglages ? <><ArrowLeft size={18} /> Pads</> : <><Settings2 size={18} /> Réglages</>}
              </button>
            </div>
          </footer>
        </>
      )}

      {dropping && (
        <div className="drop-zone">
          <strong>Dépose tes sons ou un dossier ici</strong>
          <span>{etat?.formats.join(", ")}</span>
        </div>
      )}
    </div>
  );
}
