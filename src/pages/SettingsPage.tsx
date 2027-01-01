import { Moon, RefreshCw, Sun, SunMoon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { api, win, type Direct, type Etat } from "../api";
import { Meter } from "../components/Meter";
import { Segmented } from "../components/Segmented";
import { Switch } from "../components/Switch";
import { prefs, type Theme } from "../lib/prefs";
import type { Maj } from "../lib/useMaj";

function Row({ title, desc, children }: { title: string; desc: ReactNode; children: ReactNode }) {
  return (
    <div className="row">
      <div>
        <strong>{title}</strong>
        <p>{desc}</p>
      </div>
      <div className="row-ctl">{children}</div>
    </div>
  );
}

/** Réglage oui/non gardé dans les préférences et transmis aussitôt. */
function Option({ title, desc, lire, changer }: { title: string; desc: string; lire: () => boolean; changer: (v: boolean) => void }) {
  const [on, setOn] = useState(lire);
  return (
    <Row title={title} desc={desc}>
      <Switch on={on} onChange={(v) => { setOn(v); changer(v); }} label={title} />
    </Row>
  );
}

interface Props {
  etat: Etat;
  direct: Direct;
  theme: Theme;
  setTheme: (t: Theme) => void;
  setVoix: (v: boolean) => void;
  setMicro: (id: string) => void;
  maj: Maj;
}

export function SettingsPage({ etat, direct, theme, setTheme, setVoix, setMicro, maj }: Props) {
  return (
    <div className="settings">
      <section>
        <h2>Être entendu sur Discord</h2>
        <dl className="route">
          <dt>Les autres</dt>
          <dd>{etat.cable ?? "Aucun câble virtuel"}</dd>
          <dt>Toi</dt>
          <dd className={etat.casqueErreur ? "bad" : ""}>{etat.casque ?? etat.casqueErreur ?? "Connexion…"}</dd>
        </dl>
        <ol className="steps">
          {etat.etapes.map((e) => <li key={e}>{e}</li>)}
        </ol>
      </section>

      <section>
        <h2>Réglages</h2>
        <Row title="Envoyer aussi ma voix" desc={etat.voix ? "Ton micro part avec tes sons." : "Seuls tes sons sont envoyés. Le micro n'est pas utilisé."}>
          <Switch on={etat.voix} onChange={setVoix} label="Envoyer aussi ma voix" />
        </Row>
        {etat.voix && (
          <div className="micro">
            <select value={etat.micro ?? ""} onChange={(e) => setMicro(e.target.value)} aria-label="Micro">
              {etat.micro === null && <option value="">Aucun micro trouvé</option>}
              {etat.micros.map((m) => <option key={m.id} value={m.id}>{m.nom}</option>)}
            </select>
            <Meter niveau={etat.connexion === "active" ? direct.niveau : 0} />
            <p>Coupures : {direct.coupures}, sauts : {direct.sauts}, retard ajouté : {direct.reserveMs} ms</p>
          </div>
        )}
        <Option
          title="Superposer les sons"
          desc="Jusqu'à 8 sons en même temps. Sinon, chaque son remplace le précédent."
          lire={prefs.superposer}
          changer={(v) => { prefs.setSuperposer(v); api.superposer(v); }}
        />
        <Option
          title="Égaliser le volume des sons"
          desc="Rapproche les sons trop forts ou trop faibles, en plus du volume de chacun."
          lire={prefs.egaliser}
          changer={(v) => { prefs.setEgaliser(v); api.egaliser(v); }}
        />
        <Option
          title="Garder la fenêtre au premier plan"
          desc="Reste visible par-dessus les jeux en fenêtré ou sans bordure."
          lire={prefs.premierPlan}
          changer={(v) => { prefs.setPremierPlan(v); win.premierPlan(v); }}
        />
        <Row title="Mises à jour" desc={maj.texte}>
          <button className="btn" onClick={() => maj.verifier()} disabled={maj.occupe}>
            <RefreshCw size={16} className={maj.etape === "verification" ? "spin" : ""} /> Vérifier
          </button>
        </Row>
        <Option
          title="Chercher les mises à jour tout seul"
          desc="Au démarrage, puis toutes les 6 heures. Rien ne s'installe sans ton accord."
          lire={prefs.majAuto}
          changer={maj.setAuto}
        />
        <Row title="Apparence" desc="Auto suit le thème de Windows.">
          <Segmented<Theme>
            label="Apparence"
            value={theme}
            onChange={setTheme}
            options={[
              { value: "auto", label: "Auto", icon: <SunMoon size={15} /> },
              { value: "light", label: "Clair", icon: <Sun size={15} /> },
              { value: "dark", label: "Sombre", icon: <Moon size={15} /> },
            ]}
          />
        </Row>
        <Row title="Tes fichiers" desc="Les sons sont lus là où ils se trouvent, sans copie. Un fichier supprimé, déplacé ou renommé quitte son pad.">{null}</Row>
        <Row title="Raccourcis, même en jeu" desc="Alt+1 à Alt+9 jouent les 9 premiers pads, ou arrêtent celui en cours. Alt+0 arrête tout. Clic droit sur un pad pour choisir un autre raccourci.">{null}</Row>
        <Row title="Pertes signalées par Windows" desc="Depuis le lancement. Quelques-unes au démarrage sont normales.">{direct.pertes}</Row>
      </section>
    </div>
  );
}
