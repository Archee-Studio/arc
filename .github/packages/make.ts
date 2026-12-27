import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const NFPM = "github.com/goreleaser/nfpm/v2/cmd/nfpm@v2.49.2";
const ABOUT = "Language for machines, and the command that checks and draws them";
const HOME = "https://github.com/Archee-Studio/arc";
const LINUX = [
  { target: "linux-x86_64", arch: "amd64" },
  { target: "linux-arm64", arch: "arm64" },
];

const given = process.argv[2];
if (!given) throw new Error("usage: bun run .github/packages/make.ts FOLDER");
const folder = resolve(given);
const version = readFileSync(join(import.meta.dir, "../..", "VERSION"), "utf8").trim();
const file = (target: string, ending: string) => `arc-${version}-${target}.${ending}`;
const link = (name: string) => `${HOME}/releases/download/v${version}/${name}`;
const sum = (name: string) => new Bun.CryptoHasher("sha256").update(readFileSync(join(folder, name))).digest("hex");

const run = (...command: string[]) => {
  const done = Bun.spawnSync(command, { stdout: "inherit", stderr: "inherit" });
  if (done.exitCode !== 0) throw new Error(`${command[0]} failed`);
};

const linux = ({ target, arch }: (typeof LINUX)[number]) => {
  const space = mkdtempSync(join(tmpdir(), "arc-"));
  run("tar", "-xzf", join(folder, file(target, "tar.gz")), "-C", space);
  const from = join(space, `arc-${version}-${target}`);
  const docs = "/usr/share/doc/archee-arc";
  const recipe = {
    name: "archee-arc",
    arch,
    version,
    section: "science",
    maintainer: "Archee Studio <team@archee.studio>",
    vendor: "Archee Studio",
    description: ABOUT,
    homepage: HOME,
    license: "Apache-2.0",
    conflicts: ["arc"],
    contents: [
      { src: join(from, "arc"), dst: "/usr/bin/arc", file_info: { mode: 0o755 } },
      { src: join(from, "LICENSE"), dst: `${docs}/copyright`, file_info: { mode: 0o644 } },
      { src: join(from, "NOTICE"), dst: `${docs}/NOTICE`, file_info: { mode: 0o644 } },
    ],
    overrides: {
      deb: { depends: ["libc6 (>= 2.35)", "libgcc-s1"] },
      rpm: { depends: ["glibc >= 2.35", "libgcc"] },
    },
  };
  const config = join(space, "nfpm.json");
  writeFileSync(config, JSON.stringify(recipe));
  for (const kind of ["deb", "rpm"]) {
    run("go", "run", NFPM, "package", "--config", config, "--packager", kind, "--target", join(folder, file(target, kind)));
  }
  rmSync(space, { recursive: true });
};

const download = (target: string) =>
  [`      url "${link(file(target, "tar.gz"))}"`, `      sha256 "${sum(file(target, "tar.gz"))}"`].join("\n");

const homebrew = () => `class Arc < Formula
  desc "${ABOUT}"
  homepage "${HOME}"
  version "${version}"
  license "Apache-2.0"

  on_macos do
    on_arm do
${download("macos-arm64")}
    end
  end

  on_linux do
    on_intel do
${download("linux-x86_64")}
    end
    on_arm do
${download("linux-arm64")}
    end
  end

  def install
    bin.install "arc"
  end

  test do
    system bin/"arc", "init", "plate", "demo"
    assert_match "pass:", shell_output("#{bin}/arc verify demo/plate.arcl")
  end
end
`;

const scoop = () => {
  const name = file("windows-x86_64", "zip");
  const manifest = {
    version,
    description: ABOUT,
    homepage: HOME,
    license: "Apache-2.0",
    architecture: { "64bit": { url: link(name), hash: sum(name), extract_dir: `arc-${version}-windows-x86_64` } },
    bin: "arc.exe",
  };
  return `${JSON.stringify(manifest, null, 4)}\n`;
};

for (const build of LINUX) linux(build);
writeFileSync(join(folder, "arc.rb"), homebrew());
writeFileSync(join(folder, "archee-arc.json"), scoop());
const names = readdirSync(folder)
  .filter((name) => /\.(tar\.gz|zip|deb|rpm|vsix)$/.test(name))
  .sort();
writeFileSync(join(folder, "checksums.txt"), names.map((name) => `${sum(name)}  ${name}\n`).join(""));
console.log(`${names.length} files, a Homebrew formula and a Scoop manifest`);
