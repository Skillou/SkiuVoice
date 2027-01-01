import { Search, Shuffle, Star, TriangleAlert, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, nomDe, type Direct, type Etat } from "../api";
import { Pad, PadVide } from "../components/Pad";
import { SonDialog } from "../components/SonDialog";

const NB_RACCOURCIS = 9;

/** Pour chercher sans tenir compte des accents ni des majuscules. */
const simplifier = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

interface Props {
  etat: Etat;
  lectures: Direct["lectures"];
}

function Alerte({ titre, messages, bouton, onClick }: { titre: string; messages: string[]; bouton: string; onClick: () => void }) {
  return (
    <div className="notice warn" role="alert">
      <TriangleAlert size={18} />
      <div>
        <strong>{titre}</strong>
        <ul>{messages.map((m) => <li key={m}>{m}</li>)}</ul>
      </div>
      <button className="btn" onClick={onClick}>{bouton}</button>
    </div>
  );
}

export function PadsPage({ etat, lectures }: Props) {
  const { sons, erreurs, illisibles, raccourcisPris } = etat;
  const [choisi, setChoisi] = useState<string | null>(null);
  const [texte, setTexte] = useState("");
  const [favoris, setFavoris] = useState(false);
  const champ = useRef<HTMLInputElement>(null);
  const fermer = useCallback(() => setChoisi(null), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") champ.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const actif = etat.connexion === "active";
  const rang = sons.findIndex((s) => s.fichier === choisi);
  const touche = (i: number) => (i < NB_RACCOURCIS && !raccourcisPris.includes(i + 1) ? i + 1 : null);
  const cherche = simplifier(texte.trim());
  const filtre = cherche !== "" || favoris;
  // Le rang dans la liste complète identifie le pad : il doit survivre au filtre.
  const visibles = sons
    .map((son, i) => ({ son, i }))
    .filter(({ son }) => (!favoris || son.favori) && simplifier(nomDe(son)).includes(cherche));
  const libres = filtre ? [] : Array.from({ length: Math.max(0, NB_RACCOURCIS - sons.length) }, (_, i) => sons.length + i);

  const auHasard = () => {
    const choix = visibles.filter(({ i }) => (lectures[i] ?? null) === null);
    if (choix.length > 0) api.jouer(choix[Math.floor(Math.random() * choix.length)].i);
  };

  return (
    <div className="pads-page">
      {erreurs.length > 0 && (
        <Alerte titre={erreurs.length > 1 ? "Des fichiers posent problème" : "Un fichier pose problème"} messages={erreurs} bouton="Masquer" onClick={api.masquerErreurs} />
      )}
      {illisibles.length > 0 && (
        <Alerte titre="Sons impossibles à charger" messages={illisibles} bouton="Retirer de la liste" onClick={api.retirerIllisibles} />
      )}
      {raccourcisPris.length > 0 && (
        <div className="notice warn">
          <TriangleAlert size={18} />
          <div>
            <strong>Raccourcis indisponibles</strong>
            <p>Déjà pris par une autre application : {raccourcisPris.map((n) => `Alt+${n}`).join(", ")}.</p>
          </div>
        </div>
      )}
      {sons.length > 0 && (
        <div className="outils">
          <label className="recherche">
            <Search size={18} />
            <input
              ref={champ}
              value={texte}
              placeholder="Chercher un son (Ctrl+F)"
              aria-label="Chercher un son"
              onChange={(e) => setTexte(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setTexte("")}
            />
            {texte && <button onClick={() => setTexte("")} aria-label="Effacer la recherche"><X size={18} /></button>}
          </label>
          <button className={`btn${favoris ? " on" : ""}`} aria-pressed={favoris} onClick={() => setFavoris(!favoris)}>
            <Star size={18} fill={favoris ? "currentColor" : "none"} /> Favoris
          </button>
          <button className="btn" onClick={auHasard} disabled={!actif || visibles.length === 0}><Shuffle size={18} /> Au hasard</button>
        </div>
      )}
      {filtre && visibles.length === 0 ? (
        <p className="rien">{cherche ? "Aucun son ne porte ce nom." : "Aucun favori. Clic droit sur un pad pour en ajouter un."}</p>
      ) : (
        <div className={`pads${sons.length > NB_RACCOURCIS || filtre ? " beaucoup" : ""}`}>
          {visibles.map(({ son, i }) => (
            <Pad key={son.fichier} son={son} index={i} touche={touche(i)} avance={lectures[i] ?? null} disabled={!actif} onRegler={setChoisi} />
          ))}
          {!etat.chargement && libres.map((i) => <PadVide key={i} touche={i + 1} />)}
        </div>
      )}
      {rang >= 0 && (
        <SonDialog key={choisi} son={sons[rang]} rang={rang} nbSons={sons.length} pris={raccourcisPris} ecoutable={actif && etat.casque !== null} onClose={fermer} />
      )}
    </div>
  );
}
