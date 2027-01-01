// Écrit `latest.json`, que les applications installées lisent pour se mettre à jour.
// Refuse une signature que l'application n'accepterait pas (mauvaise clé dans les secrets).
// Usage : node scripts/latest.mjs [fichier des nouveautés]
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const dossier = new URL("../src-tauri/target/release/bundle/nsis/", import.meta.url);
const nom = `${config.productName}_${config.version}_x64-setup.exe`;
const signature = readFileSync(new URL(`${nom}.sig`, dossier), "utf8").trim();

/** Format minisign : 2 octets d'algorithme, 8 d'identifiant de clé, puis la donnée. */
const decoder = (texte) => {
  const octets = Buffer.from(Buffer.from(texte, "base64").toString("utf8").split("\n")[1], "base64");
  return { algo: octets.toString("latin1", 0, 2), cle: octets.subarray(2, 10), donnee: octets.subarray(10) };
};
const publique = decoder(config.plugins.updater.pubkey);
const signe = decoder(signature);
const fichier = readFileSync(new URL(nom, dossier));
const message = signe.algo === "ED" ? createHash("blake2b512").update(fichier).digest() : fichier;
const cle = createPublicKey({
  key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), publique.donnee]),
  format: "der",
  type: "spki",
});
if (!publique.cle.equals(signe.cle) || !verify(null, message, cle, signe.donnee)) {
  console.error("La signature ne correspond pas à la clé publique de tauri.conf.json : vérifie les secrets du dépôt.");
  process.exit(1);
}

const latest = {
  version: config.version,
  notes: process.argv[2] ? readFileSync(process.argv[2], "utf8").trim() : "",
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature,
      url: `https://github.com/Skillou/SkiuVoice/releases/download/v${config.version}/${nom}`,
    },
  },
};
writeFileSync(new URL("latest.json", dossier), JSON.stringify(latest, null, 2));
console.log(`latest.json écrit pour ${config.version}, signature vérifiée.`);
