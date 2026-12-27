import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dir, "..");
const targets = ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];
const run = (args: string[]) => {
  const done = Bun.spawnSync(["cargo", ...args], { cwd: root });
  if (done.exitCode !== 0) throw new Error(done.stderr.toString());
  return done.stdout.toString();
};

type Crate = { name: string; version: string; license: string | null; source: string | null; manifest_path: string };
const { packages } = JSON.parse(run(["metadata", "--locked", "--format-version", "1"])) as { packages: Crate[] };
const built = new Set(
  targets.flatMap((target) =>
    run(["tree", "--locked", "--package", "arc", "--edges", "normal", "--target", target, "--prefix", "none", "--format", "{p}"])
      .split("\n")
      .map((line) => line.split(" ").slice(0, 2).join(" ")),
  ),
);
const crates = packages
  .filter((one) => one.source && built.has(`${one.name} v${one.version}`))
  .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1));

const own = [
  {
    name: "engines/cad/font/ArcLettering.ttf",
    license: "OFL-1.1",
    note: "a renamed subset of Rounded M+ 1p, Copyright 2016 The Rounded M+ Project Authors",
    text: readFileSync(join(root, "engines/cad/font/OFL.txt"), "utf8"),
  },
  {
    name: "tools/arc/src/change/patterns.pat",
    license: "MIT",
    note: "hatch patterns of ezdxf, Copyright (c) 2020, Manfred Moitzi",
    text: "",
  },
];

const texts = new Map<string, string[]>();
const keep = (text: string, who: string) => {
  const clean = text.replaceAll("\r\n", "\n").split("\n").map((line) => line.trimEnd()).join("\n").trim();
  const key = clean.split("\n").map((line) => line.trim()).join("\n");
  const found = [...texts.keys()].find((known) => known.split("\n").map((line) => line.trim()).join("\n") === key);
  const at = found ?? clean;
  texts.set(at, [...(texts.get(at) ?? []), who]);
};

const rows: string[] = [];
for (const crate of crates) {
  const who = `${crate.name} ${crate.version}`;
  rows.push(`${who}  ${crate.license ?? "see its text"}  https://crates.io/crates/${crate.name}/${crate.version}`);
  const folder = dirname(crate.manifest_path);
  const names = readdirSync(folder).filter((name) => /licen[cs]e|copying|notice/i.test(name) && !/\.(rs|toml)$/.test(name));
  const mit = names.filter((name) => /mit/i.test(name));
  const free = (crate.license ?? "").includes("MIT") && !(crate.license ?? "").includes("AND") && mit.length > 0;
  for (const name of (free ? mit : names).sort()) {
    try {
      keep(readFileSync(join(folder, name), "utf8"), who);
    } catch (error) {
      if ((error as { code?: string }).code !== "EISDIR") throw error;
      for (const inner of readdirSync(join(folder, name)).sort()) keep(readFileSync(join(folder, name, inner), "utf8"), who);
    }
  }
  if (names.length === 0) rows.push(`    its package carries no licence text; the terms are those of ${crate.license}`);
}
for (const one of own) if (one.text) keep(one.text, one.name);

const parts = [
  "Arc\nCopyright 2026 Archee Studio\n\nArc is licensed under the Apache License 2.0, see LICENSE. It holds and builds in the work of others, listed here with their terms.",
  `In this repository\n\n${own.map((one) => `${one.name}  ${one.license}\n    ${one.note}`).join("\n")}`,
  `Built into the arc command\n\n${rows.join("\n")}`,
  ...[...texts].map(([text, who]) => `For ${who.join(", ")}\n\n${text}`),
];
const notice = `${parts.join(`\n\n${"-".repeat(80)}\n\n`)}\n`;

const path = join(root, "NOTICE");
if (process.argv.includes("--check")) {
  let kept = "";
  try {
    kept = readFileSync(path, "utf8");
  } catch {}
  if (kept !== notice) {
    console.error("NOTICE does not match the crates that arc is built from; run `just notice`");
    process.exit(1);
  }
} else {
  writeFileSync(path, notice);
}
console.log(`ok NOTICE, ${crates.length} crates, ${texts.size} texts`);
