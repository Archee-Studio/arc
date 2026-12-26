import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const folder = process.argv[2];
if (!folder) throw new Error("usage: bun run .github/formula.ts FOLDER");
const version = readFileSync(join(import.meta.dir, "..", "VERSION"), "utf8").trim();
const sum = (name: string) => new Bun.CryptoHasher("sha256").update(readFileSync(join(folder, name))).digest("hex");
const download = (target: string, indent: string) => {
  const name = `arc-${version}-${target}.tar.gz`;
  return [
    `${indent}url "https://github.com/Archee-Studio/arc/releases/download/v${version}/${name}"`,
    `${indent}sha256 "${sum(name)}"`,
  ].join("\n");
};

const formula = `class Arc < Formula
  desc "Language for machines, and the command that checks and draws them"
  homepage "https://github.com/Archee-Studio/arc"
  version "${version}"
  license "Apache-2.0"

  on_macos do
    on_arm do
${download("macos-arm64", "      ")}
    end
  end

  on_linux do
    on_intel do
${download("linux-x86_64", "      ")}
    end
    on_arm do
${download("linux-arm64", "      ")}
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
writeFileSync(join(folder, "arc.rb"), formula);

const names = readdirSync(folder).filter((name) => /\.(tar\.gz|vsix)$/.test(name)).sort();
writeFileSync(join(folder, "checksums.txt"), names.map((name) => `${sum(name)}  ${name}\n`).join(""));
console.log(`${names.length} files, one formula`);
