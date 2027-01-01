import { TriangleAlert } from "lucide-react";
import { useCallback, useState } from "react";
import type { Direct, Etat } from "../api";
import { Pad, PadVide } from "../components/Pad";
import { SonDialog } from "../components/SonDialog";

const NB_RACCOURCIS = 9;

interface Props {
  etat: Etat;
  lectures: Direct["lectures"];
}

export function PadsPage({ etat, lectures }: Props) {
  const { sons, erreurs, raccourcisPris } = etat;
  const [choisi, setChoisi] = useState<string | null>(null);
  const fermer = useCallback(() => setChoisi(null), []);
  const rang = sons.findIndex((s) => s.fichier === choisi);
  const touche = (i: number) => (i < NB_RACCOURCIS && !raccourcisPris.includes(i + 1) ? i + 1 : null);
  const libres = Array.from({ length: Math.max(0, NB_RACCOURCIS - sons.length) }, (_, i) => sons.length + i);

  return (
    <div className="pads-page">
      {erreurs.length > 0 && (
        <div className="notice warn" role="alert">
          <TriangleAlert size={18} />
          <div>
            <strong>{erreurs.length > 1 ? "Des fichiers posent problème" : "Un fichier pose problème"}</strong>
            <ul>{erreurs.map((e) => <li key={e}>{e}</li>)}</ul>
          </div>
        </div>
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
      <div className={`pads${sons.length > NB_RACCOURCIS ? " beaucoup" : ""}`}>
        {sons.map((son, i) => (
          <Pad key={son.fichier} son={son} index={i} touche={touche(i)} avance={lectures[i] ?? null} disabled={etat.connexion !== "active"} onRegler={setChoisi} />
        ))}
        {!etat.chargement && libres.map((i) => <PadVide key={i} touche={i + 1} />)}
      </div>
      {rang >= 0 && (
        <SonDialog key={choisi} son={sons[rang]} rang={rang} nbPlaces={Math.min(NB_RACCOURCIS, sons.length)} pris={raccourcisPris} onClose={fermer} />
      )}
    </div>
  );
}
