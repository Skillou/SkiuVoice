import { Plus, SlidersHorizontal } from "lucide-react";
import { memo } from "react";
import { api, type Son } from "../api";

const NB_COULEURS = 8;

function duree(s: number) {
  if (s < 60) return `${s.toFixed(1).replace(".", ",")} s`;
  const t = Math.round(s);
  return `${Math.floor(t / 60)} min ${String(t % 60).padStart(2, "0")}`;
}

interface Props {
  son: Son;
  index: number;
  /** Chiffre à taper avec Alt, ou `null` si le pad n'a pas de raccourci. */
  touche: number | null;
  /** De 0 à 1, ou `null` si le son est arrêté. */
  avance: number | null;
  disabled: boolean;
  onRegler: (fichier: string) => void;
}

export const Pad = memo(function Pad({ son, index, touche, avance, disabled, onRegler }: Props) {
  const live = avance !== null;
  return (
    <div className="pad-case" onContextMenu={(e) => { e.preventDefault(); onRegler(son.fichier); }}>
    <button
      className={`pad c${index % NB_COULEURS}${live ? " live" : ""}`}
      onClick={() => api.jouer(index)}
      disabled={disabled}
      title={live ? "Arrêter" : son.nom}
    >
      {live && <span className="pad-fill" style={{ transform: `scaleX(${avance})` }} />}
      <span className="pad-key">{touche !== null && <><small>Alt</small>{touche}</>}</span>
      <span className="pad-name">{son.nom}</span>
      <span className="pad-time">{live ? duree(son.secondes * (1 - avance)) : duree(son.secondes)}</span>
    </button>
    <button className="pad-regler" onClick={() => onRegler(son.fichier)} title="Volume, raccourci, suppression" aria-label={`Régler ${son.nom}`}>
      <SlidersHorizontal size={17} />
    </button>
    </div>
  );
});

/** Emplacement libre : un clic ouvre le choix de fichiers. */
export function PadVide({ touche }: { touche: number }) {
  return (
    <button className="pad vide" onClick={api.ajouter} aria-label="Ajouter un son">
      <span className="pad-key"><small>Alt</small>{touche}</span>
      <Plus size={26} />
    </button>
  );
}
