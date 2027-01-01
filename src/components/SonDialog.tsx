import { ArrowLeft, ArrowRight, FolderOpen, Headphones, Square, Star, Trash2, Volume2, X } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, nomDe, reglageDe, texteRaccourci, type Raccourci, type Reglage, type Son } from "../api";
import { duree, NB_COULEURS } from "./Pad";
import { Slider } from "./Slider";
import { Switch } from "./Switch";

const TOUCHES = [1, 2, 3, 4, 5, 6, 7, 8, 9];
/** Précision de la découpe : le dixième de seconde. */
const PAS = 10;
const MODIFICATEURS = ["Control", "Alt", "Shift", "Meta", "AltGraph"];

/** `keyCode` est le code de touche de Windows, le même que celui attendu par les raccourcis globaux. */
function lireTouche(e: KeyboardEvent): Raccourci {
  const c = e.keyCode;
  const lettreOuChiffre = (c >= 48 && c <= 57) || (c >= 65 && c <= 90);
  const nom = lettreOuChiffre ? String.fromCharCode(c) : c >= 96 && c <= 105 ? `Pavé ${c - 96}` : e.key === " " ? "Espace" : e.key;
  return { ctrl: e.ctrlKey, alt: e.altKey, maj: e.shiftKey, touche: c, nom };
}

interface Props {
  son: Son;
  rang: number;
  nbSons: number;
  /** Touches déjà prises par une autre application. */
  pris: number[];
  /** Le casque est-il prêt à jouer un son ? */
  ecoutable: boolean;
  onClose: () => void;
}

export function SonDialog({ son, rang, nbSons, pris, ecoutable, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [r, setR] = useState<Reglage>(() => reglageDe(son));
  const [saisie, setSaisie] = useState(false);
  const [refus, setRefus] = useState<string | null>(null);

  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal();
  }, []);

  const changer = (modif: Partial<Reglage>) => {
    const nouveau = { ...r, ...modif };
    setR(nouveau);
    api.reglerSon(son.fichier, nouveau);
  };

  const definirRaccourci = (raccourci: Raccourci | null) => {
    setSaisie(false);
    api.definirRaccourci(son.fichier, raccourci).then(() => setRefus(null), (e) => setRefus(String(e)));
  };

  const surTouche = (e: KeyboardEvent) => {
    if (!saisie) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") setSaisie(false);
    else if (!MODIFICATEURS.includes(e.key)) definirRaccourci(lireTouche(e));
  };

  const total = Math.max(1, Math.floor(son.secondes * PAS));
  const debut = Math.min(Math.round(r.debut * PAS), total - 1);
  const fin = r.fin === null ? total : Math.min(Math.round(r.fin * PAS), total);

  return (
    <dialog
      ref={ref}
      className="son-dialog"
      aria-label={`Réglages de ${nomDe(son)}`}
      onClose={onClose}
      onPointerDown={(e) => {
        // Seul un clic hors de la boîte ferme : la marge intérieure en fait partie.
        const b = e.currentTarget.getBoundingClientRect();
        if (e.clientX < b.left || e.clientX > b.right || e.clientY < b.top || e.clientY > b.bottom) onClose();
      }}
    >
      <header>
        <h2>{nomDe(son)}</h2>
        <button onClick={onClose} aria-label="Fermer"><X size={20} /></button>
      </header>
      <section className="ligne">
        <input className="champ" value={r.nom ?? ""} maxLength={80} placeholder={son.nomFichier} aria-label="Nom affiché" onChange={(e) => changer({ nom: e.target.value || null })} />
        <button className={`btn${r.favori ? " on" : ""}`} aria-pressed={r.favori} onClick={() => changer({ favori: !r.favori })}>
          <Star size={18} fill={r.favori ? "currentColor" : "none"} /> Favori
        </button>
      </section>
      <section>
        <h3>Volume de ce son</h3>
        <div className="volume">
          <Volume2 size={20} />
          <Slider value={Math.round(r.volume * 100)} min={0} max={200} label="Volume de ce son" onChange={(v) => changer({ volume: v / 100 })} />
          <output>{Math.round(r.volume * 100)} %</output>
        </div>
      </section>
      <section className="partie">
        <h3>Partie jouée</h3>
        <div className="volume">
          <span>Début</span>
          <Slider value={debut} min={0} max={total} label="Début" texte={duree(debut / PAS)} onChange={(v) => changer({ debut: Math.min(v, fin - 1) / PAS })} />
          <output>{duree(debut / PAS)}</output>
        </div>
        <div className="volume">
          <span>Fin</span>
          <Slider
            value={fin}
            min={0}
            max={total}
            label="Fin"
            texte={duree(fin / PAS)}
            onChange={(v) => changer({ fin: v >= total ? null : Math.max(v, debut + 1) / PAS })}
          />
          <output>{duree(fin / PAS)}</output>
        </div>
      </section>
      <section className="ligne">
        <h3>Jouer en boucle</h3>
        <Switch on={r.boucle} onChange={(boucle) => changer({ boucle })} label="Jouer en boucle" />
      </section>
      <section>
        <h3>Couleur</h3>
        <div className="couleurs">
          <button className={r.couleur === null ? "on" : ""} aria-pressed={r.couleur === null} onClick={() => changer({ couleur: null })} title="Selon la place du pad">A</button>
          {Array.from({ length: NB_COULEURS }, (_, c) => (
            <button key={c} className={`c${c}${r.couleur === c ? " on" : ""}`} aria-pressed={r.couleur === c} aria-label={`Couleur ${c + 1}`} onClick={() => changer({ couleur: c })} />
          ))}
        </div>
      </section>
      <section>
        <h3>Place et raccourci Alt +</h3>
        <div className="touches">
          <button disabled={rang === 0} onClick={() => api.placer(son.fichier, rang - 1)} aria-label="Avancer d'une place"><ArrowLeft size={16} /></button>
          {TOUCHES.map((n) => (
            <button
              key={n}
              className={rang === n - 1 ? "on" : ""}
              aria-pressed={rang === n - 1}
              disabled={rang === n - 1 || n > nbSons || pris.includes(n)}
              onClick={() => api.placer(son.fichier, n - 1)}
            >
              {n}
            </button>
          ))}
          <button disabled={rang >= nbSons - 1} onClick={() => api.placer(son.fichier, rang + 1)} aria-label="Reculer d'une place"><ArrowRight size={16} /></button>
        </div>
        <p>Échange sa place avec le son qui s'y trouve.</p>
      </section>
      <section>
        <div className="ligne">
          <h3>Raccourci personnalisé</h3>
          <div className="deck-actions">
            <button className={`btn${saisie ? " on" : ""}`} onClick={() => setSaisie(!saisie)} onKeyDown={surTouche} onBlur={() => setSaisie(false)}>
              {saisie ? "Appuie sur les touches…" : son.raccourci ? texteRaccourci(son.raccourci) : "Choisir"}
            </button>
            {son.raccourci && <button className="btn icon" onClick={() => definirRaccourci(null)} aria-label="Enlever le raccourci"><X size={18} /></button>}
          </div>
        </div>
        {refus && <p className="erreur" role="alert">Raccourci refusé : {refus}.</p>}
        {!refus && son.raccourciRefuse && <p className="erreur" role="alert">Une autre application utilise déjà ce raccourci.</p>}
      </section>
      <p className="chemin">{son.fichier}</p>
      <footer>
        <button className="btn" onClick={() => { api.retirer(son.fichier); onClose(); }} title="Le fichier reste sur ton disque"><Trash2 size={18} /> Retirer</button>
        <button className="btn icon" onClick={() => api.montrer(son.fichier)} title="Montrer le fichier" aria-label="Montrer le fichier"><FolderOpen size={18} /></button>
        <button className="btn icon" onClick={api.toutArreter} title="Arrêter" aria-label="Arrêter"><Square size={16} fill="currentColor" /></button>
        <button className="btn" onClick={() => api.ecouter(son.fichier)} disabled={!ecoutable} title="Les autres n'entendent rien"><Headphones size={18} /> Écouter seul</button>
      </footer>
    </dialog>
  );
}
