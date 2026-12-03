// Check the web page's WebAssembly build against the page that uses it, then
// run the fileserver's boot ROM in it, frame by frame, as web/app.js does.
//
//   node scripts/dist/web-boot.mjs PKG_DIR APP_JS ROM
//
// PKG_DIR holds wasm-bindgen's icon_web.js and icon_web_bg.wasm. Fails when
// app.js imports a name the module no longer exports, calls a Network method
// it no longer has, or when the ROM does not reach its diagnostics screen.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [pkgDir, appJs, romPath] = process.argv.slice(2);
if (!romPath) {
  console.error("usage: web-boot.mjs PKG_DIR APP_JS ROM");
  process.exit(2);
}
const fail = (msg) => {
  console.error(`::error::${msg}`);
  process.exit(1);
};

const m = await import(pathToFileURL(resolve(pkgDir, "icon_web.js")).href);
m.initSync({ module: readFileSync(resolve(pkgDir, "icon_web_bg.wasm")) });

// What app.js takes from the module, and what it calls on its Network.
const app = readFileSync(appJs, "utf8");
const imports = app.match(/import\s+init\s*,\s*\{([^}]*)\}\s*from\s*["']\.\/pkg\/icon_web\.js["']/);
if (!imports) fail(`${appJs} no longer imports ./pkg/icon_web.js as expected`);
const names = imports[1].split(",").map((s) => s.trim()).filter(Boolean);
const missing = names.filter((n) => !(n in m));
if (missing.length) fail(`app.js imports what icon-web no longer exports: ${missing.join(", ")}`);
const methods = [...new Set([...app.matchAll(/\bnet\.([a-z_0-9]+)\(/g)].map((x) => x[1]))];
const noMethod = methods.filter((n) => typeof m.Network.prototype[n] !== "function");
if (noMethod.length) fail(`app.js calls Network methods icon-web no longer has: ${noMethod.join(", ")}`);
console.log(`app.js: ${names.length} imports and ${methods.length} Network methods, all there`);

// The page's network: the fileserver in slot 0 and one workstation.
const rom = readFileSync(romPath);
const net = new m.Network();
net.set_rom("lexicon", rom);
net.set_rom("icon", rom);
net.set_ram_kb(512);
net.power_on(0, Date.now() / 1000);
const t0 = performance.now();
let status = "";
for (let f = 1; f <= 60 * 25; f++) {
  net.run_frame();
  status = net.status(0);
  // F800:18xx: the ROM's diagnostics (no disk, so it stops there).
  if (/F800:18[0-9A-F]{2}/.test(status) && f > 60) break;
}
const px = net.screen(0);
let lit = 0;
for (let i = 0; i < px.length; i += 4) if (px[i] | px[i + 1] | px[i + 2]) lit++;
const took = ((performance.now() - t0) / 1000).toFixed(1);
console.log(`fileserver: ${status}, ${lit} of ${px.length / 4} pixels lit, ${took} s`);
if (!/F800:18[0-9A-F]{2}/.test(status)) fail(`the ROM did not reach its diagnostics in 25 emulated seconds (${status})`);
if (lit < 1000) fail(`the fileserver's screen stayed dark (${lit} pixels lit)`);
