import { Trash2, Volume2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, type Son } from "../api";
import { Slider } from "./Slider";

const TOUCHES = [1, 2, 3, 4, 5, 6, 7, 8, 9];

interface Props {
  son: Son;
  rang: number;
  /** Nombre de touches qui ont un son. */
  nbPlaces: number;
  /** Touches déjà prises par une autre application. */
  pris: number[];
  onClose: () => void;
}

export function SonDialog({ son, rang, nbPlaces, pris, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [volume, setVolume] = useState(Math.round(son.volume * 100));
  const [confirmer, setConfirmer] = useState(false);

  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal();
  }, []);

  return (
    <dialog
      ref={ref}
      className="son-dialog"
      aria-label={`Réglages de ${son.nom}`}
      onClose={onClose}
      onPointerDown={(e) => {
        // Seul un clic hors de la boîte ferme : la marge intérieure en fait partie.
        const r = e.currentTarget.getBoundingClientRect();
        if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) onClose();
      }}
    >
      <header>
        <h2>{son.nom}</h2>
        <button onClick={onClose} aria-label="Fermer"><X size={20} /></button>
      </header>
      <section>
        <h3>Volume de ce son</h3>
        <div className="volume">
          <Volume2 size={20} />
          <Slider
            value={volume}
            min={0}
            max={200}
            label="Volume de ce son"
            onChange={(v) => {
              setVolume(v);
              api.volumeSon(son.fichier, v);
            }}
          />
          <output>{volume} %</output>
        </div>
      </section>
      <section>
        <h3>Raccourci Alt +</h3>
        <div className="touches">
          {TOUCHES.map((n) => (
            <button
              key={n}
              className={rang === n - 1 ? "on" : ""}
              aria-pressed={rang === n - 1}
              disabled={rang === n - 1 || n > nbPlaces || pris.includes(n)}
              onClick={() => api.placer(son.fichier, n - 1)}
            >
              {n}
            </button>
          ))}
        </div>
        <p>Échange sa place avec le son qui a déjà cette touche.</p>
      </section>
      <footer>
        {confirmer ? (
          <>
            <button className="btn" onClick={() => setConfirmer(false)}>Annuler</button>
            <button className="btn danger" onClick={() => { api.supprimer(son.fichier); onClose(); }}>
              <Trash2 size={18} /> Mettre à la Corbeille
            </button>
          </>
        ) : (
          <button className="btn" onClick={() => setConfirmer(true)}><Trash2 size={18} /> Supprimer</button>
        )}
      </footer>
    </dialog>
  );
}
