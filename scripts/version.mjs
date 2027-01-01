// Vérifie que tous les fichiers portent la même version et affiche ses nouveautés.
// Avec un tag en argument (v1.2.3), vérifie aussi qu'il correspond.
import { readFileSync } from "node:fs";

const lire = (f) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const arreter = (message) => {
  console.error(message);
  process.exit(1);
};

const version = JSON.parse(lire("src-tauri/tauri.conf.json")).version;
const autres = {
  "package.json": JSON.parse(lire("package.json")).version,
  "package-lock.json": JSON.parse(lire("package-lock.json")).version,
  "Cargo.toml": lire("src-tauri/Cargo.toml").match(/^version = "(.+)"$/m)?.[1],
  "Cargo.lock": lire("src-tauri/Cargo.lock").match(/name = "skiu-voice"\nversion = "(.+)"/)?.[1],
};
for (const [fichier, v] of Object.entries(autres)) {
  if (v !== version) arreter(`${fichier} : version ${v}, attendue ${version}`);
}

const tag = process.argv[2];
if (tag && tag !== `v${version}`) arreter(`Tag ${tag} différent de la version v${version}`);

const section = lire("CHANGELOG.md")
  .split(/^## /m)
  .find((s) => s.startsWith(`${version}\n`));
if (!section) arreter(`Aucune nouveauté pour ${version} dans CHANGELOG.md`);
console.log(section.slice(version.length).trim());
