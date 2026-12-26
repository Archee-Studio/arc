
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const out = process.argv[2];
if (!out) {
  console.error("usage: node check.mjs <wasm-bindgen --target nodejs output directory>");
  process.exit(2);
}
const geom = createRequire(import.meta.url)(resolve(out, "archee_geom.js"));
const file = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), "..", "cases.json"), "utf8"));

const wire = (arg) => (Array.isArray(arg) ? Float64Array.from(arg) : arg);
let failed = 0;
for (const c of file.cases) {
  let got;
  let thrown = null;
  try {
    got = Array.from(geom[c.op](...c.args.map(wire)));
  } catch (error) {
    thrown = error;
  }
  let problem = null;
  if (c.error) {
    if (!thrown) problem = `expected an error, got ${JSON.stringify(got)}`;
  } else if (thrown) {
    problem = `threw ${thrown.message}`;
  } else if (got.length !== c.expect.length || got.some((v, i) => Math.abs(v - c.expect[i]) > file.tolerance)) {
    problem = `got ${JSON.stringify(got)} want ${JSON.stringify(c.expect)}`;
  }
  if (problem) {
    failed += 1;
    console.error(`FAIL ${c.name}: ${problem}`);
  }
}
try {
  geom.trim_shape(Float64Array.from([1, 0, 0, 10, 0]), Float64Array.from([1, 20, -1, 20, 1]), 5, 0);
  failed += 1;
  console.error("FAIL the error message: nothing was thrown");
} catch (error) {
  if (!String(error.message).includes("no edge cuts the shape")) {
    failed += 1;
    console.error(`FAIL the error message: ${error.message}`);
  }
}
console.log(`${file.cases.length} cases through wasm, ${failed} failed`);
process.exit(failed ? 1 : 0);
