import { FolderOpen, Moon, Sun, SunMoon } from "lucide-react";
import type { ReactNode } from "react";
import { api, type Direct, type Etat } from "../api";
import { Meter } from "../components/Meter";
import { Segmented } from "../components/Segmented";
import { Switch } from "../components/Switch";
import type { Theme } from "../lib/prefs";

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

interface Props {
  etat: Etat;
  direct: Direct;
  theme: Theme;
  setTheme: (t: Theme) => void;
  setVoix: (v: boolean) => void;
  setMicro: (id: string) => void;
}

export function SettingsPage({ etat, direct, theme, setTheme, setVoix, setMicro }: Props) {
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
        <Row title="Dossier des sons" desc={<span className="path">{etat.dossier}</span>}>
          <button className="btn" onClick={api.ouvrirDossier}><FolderOpen size={16} /> Ouvrir</button>
        </Row>
        <Row title="Raccourcis, même en jeu" desc="Alt+1 à Alt+9 jouent les 9 premiers pads, ou arrêtent celui en cours. Alt+0 arrête tout. Clic droit sur un pad pour changer sa touche.">{null}</Row>
        <Row title="Pertes signalées par Windows" desc="Depuis le lancement. Quelques-unes au démarrage sont normales.">{direct.pertes}</Row>
      </section>
    </div>
  );
}
