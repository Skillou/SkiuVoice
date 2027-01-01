import { useRef } from "react";

const PLANCHER_DB = -60;
/** Descente de la jauge, en part de sa longueur par seconde. */
const DESCENTE = 1.5;

const position = (niveau: number) => (niveau <= 0 ? 0 : Math.min(1, Math.max(0, 1 - (20 * Math.log10(niveau)) / PLANCHER_DB)));

/** Jauge du micro : monte d'un coup, redescend doucement. */
export function Meter({ niveau }: { niveau: number }) {
  const etat = useRef({ valeur: 0, date: performance.now() });
  const maintenant = performance.now();
  const chute = ((maintenant - etat.current.date) / 1000) * DESCENTE;
  const valeur = Math.max(position(niveau), etat.current.valeur - chute, 0);
  etat.current = { valeur, date: maintenant };
  return (
    <div className="meter" role="meter" aria-label="Niveau du micro" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(valeur * 100)}>
      {/* clip-path : le dégradé garde ses couleurs en place, seule la partie visible change. */}
      <i style={{ clipPath: `inset(0 ${(1 - valeur) * 100}% 0 0 round 999px)` }} />
    </div>
  );
}
