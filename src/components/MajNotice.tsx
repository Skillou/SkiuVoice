import { Download } from "lucide-react";
import type { Maj } from "../lib/useMaj";

/** Annonce une nouvelle version, sans jamais l'installer d'elle-même. */
export function MajNotice({ maj }: { maj: Maj }) {
  const { etape, nouvelle, avance } = maj;
  if (!nouvelle || (maj.cachee && !maj.occupe)) return null;
  const pret = etape === "disponible" || etape === "erreur";
  // Les titres du changelog deviennent de simples lignes.
  const notes = nouvelle.body?.replace(/^### /gm, "").trim();

  return (
    <div className="notice info" role="status">
      <Download size={18} />
      <div>
        <strong>SkiuVoice {nouvelle.version} est disponible</strong>
        {etape === "telechargement" && <p>Téléchargement{avance === null ? "…" : ` : ${Math.round(avance * 100)} %`}</p>}
        {etape === "installation" && <p>Installation, l'application va redémarrer…</p>}
        {etape === "erreur" && <p>{maj.erreur}</p>}
        {etape === "disponible" && <p>L'application redémarrera, ce qui arrête les sons en cours.</p>}
        {pret && notes && (
          <details>
            <summary>Nouveautés</summary>
            <p className="notes">{notes}</p>
          </details>
        )}
      </div>
      {pret && (
        <div className="boutons">
          <button className="btn discret" onClick={maj.plusTard}>Plus tard</button>
          <button className="btn" onClick={maj.installer}>{etape === "erreur" ? "Réessayer" : "Mettre à jour"}</button>
        </div>
      )}
    </div>
  );
}
