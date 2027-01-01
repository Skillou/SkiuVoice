import { Plus, Repeat, SlidersHorizontal, Star } from "lucide-react";
import { memo } from "react";
import { api, nomDe, texteRaccourci, type Son } from "../api";

export const NB_COULEURS = 8;

export function duree(s: number) {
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
  const nom = nomDe(son);
  const secondes = Math.min(son.fin ?? son.secondes, son.secondes) - son.debut;
  return (
    <div className="pad-case" onContextMenu={(e) => { e.preventDefault(); onRegler(son.fichier); }}>
    <button
      className={`pad c${(son.couleur ?? index) % NB_COULEURS}${live ? " live" : ""}`}
      onClick={() => api.jouer(index)}
      disabled={disabled}
      title={live ? "Arrêter" : nom}
    >
      {live && <span className="pad-fill" style={{ transform: `scaleX(${avance})` }} />}
      <span className="pad-key">
        {touche !== null && <><small>Alt</small>{touche}</>}
        {son.raccourci && <em className={son.raccourciRefuse ? "refuse" : ""}>{texteRaccourci(son.raccourci)}</em>}
      </span>
      <span className="pad-name">{nom}</span>
      <span className="pad-time">
        {son.favori && <Star size={14} fill="currentColor" aria-label="Favori" />}
        {son.boucle && <Repeat size={14} aria-label="En boucle" />}
        {duree(live ? secondes * (1 - avance) : secondes)}
      </span>
    </button>
    <button className="pad-regler" onClick={() => onRegler(son.fichier)} title="Régler ce son" aria-label={`Régler ${nom}`}>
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
