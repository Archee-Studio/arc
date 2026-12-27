import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dir, "..");
const read = (path: string) => readFileSync(join(root, path), "utf8");
const allowed = new Set([
  ".cargo", ".gitattributes", ".github", ".gitignore", "AGENTS.md", "CHANGELOG.md", "Cargo.lock", "Cargo.toml", "LICENSE",
  "NOTICE", "README.md", "SECURITY.md", "VERSION", "compiler", "docs", "engines", "examples", "files", "justfile",
  "rust-toolchain.toml", "std", "tools",
]);
const problems: string[] = [];

const listed = Bun.spawnSync(["git", "ls-files", "--cached", "--others", "--exclude-standard"], { cwd: root });
if (listed.exitCode !== 0) throw new Error(listed.stderr.toString());
const files = listed.stdout.toString().trim().split("\n").filter((path) => existsSync(join(root, path)));

for (const name of new Set(files.map((path) => path.split("/")[0] ?? path))) {
  if (!allowed.has(name)) problems.push(`${name} does not belong at the root`);
}

const version = read("VERSION").trim();
const cargo = Bun.TOML.parse(read("Cargo.toml")) as { workspace: { package: { version: string } } };
const says = cargo.workspace.package.version;
if (says !== version) problems.push(`Cargo.toml says ${says}, VERSION says ${version}`);
const editor = JSON.parse(read("tools/vscode/package.json")) as { version: string; scripts: { package: string } };
if (editor.version !== version || !editor.scripts.package.includes(`arc-${version}.vsix`)) problems.push(`tools/vscode/package.json does not say ${version}`);
const python = Bun.TOML.parse(read("tools/python/pyproject.toml")) as { project: { version: string } };
if (python.project.version !== version) problems.push(`tools/python/pyproject.toml says ${python.project.version}, VERSION says ${version}`);

for (const path of files.filter((name) => name.endsWith(".md"))) {
  for (const [, link = ""] of read(path).matchAll(/(?:\]\(|(?:src|srcset|href)=")([^)"\s]+)/g)) {
    const target = link.split("#")[0] ?? "";
    if (!target || /^(https?|mailto):/.test(target)) continue;
    if (!existsSync(join(root, dirname(path), target))) problems.push(`${path} links to ${target}, which is missing`);
  }
}

const parts = read(".github/workflows/check.yml");
for (const path of files) {
  const name = /^tools\/arc\/tests\/([^/]+?)(?:\.rs|\/main\.rs)$/.exec(path)?.[1];
  if (name && name !== "live" && !parts.includes(`--test ${name}`)) problems.push(`.github/workflows/check.yml does not run the ${name} tests on Windows`);
}

if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`ok ${version}, ${files.length} files`);
