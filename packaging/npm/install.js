'use strict';

/**
 * postinstall: descarga el zip del release de GitHub, verifica su SHA256
 * contra el SHA256SUMS.txt del mismo release y extrae la app en vendor/.
 */

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const pkg = require('./package.json');
const platformLib = require('./lib/platform');
const download = require('./lib/download');

const VERSION = pkg.version;
const VENDOR_DIR = path.join(__dirname, 'vendor');

function run(plan) {
  const result = spawnSync(plan.command, plan.args, { stdio: 'inherit' });
  if (!result.error && result.status === 0) return result;

  if (plan.fallback) {
    console.log('No se pudo usar la extracción nativa; probando con PowerShell...');
    const fallback = spawnSync(plan.fallback.command, plan.fallback.args, { stdio: 'inherit' });
    if (!fallback.error && fallback.status === 0) return fallback;
    const detail = fallback.error ? fallback.error.message : `código ${fallback.status}`;
    throw new Error(`No se pudo extraer el zip: ${detail}`);
  }

  const detail = result.error ? result.error.message : `código ${result.status}`;
  throw new Error(`No se pudo extraer el zip con ${plan.command}: ${detail}`);
}

function runOptional(plan, warning) {
  const result = spawnSync(plan.command, plan.args, { stdio: 'ignore' });
  if (result.error || result.status !== 0) console.log(`Aviso: ${warning}`);
}

async function install() {
  if (process.env.PROMSOLE_SKIP_DOWNLOAD === '1') {
    console.log('Promsole: PROMSOLE_SKIP_DOWNLOAD=1, se omite la descarga de la app.');
    return;
  }

  const platform = process.platform;
  const asset = platformLib.assetForPlatform(platform, VERSION);
  const baseUrl = platformLib.releaseUrl(VERSION, '');
  const agent = download.makeAgent();
  const proxy = download.proxyFromEnv();
  if (proxy) console.log(`Promsole: usando el proxy ${proxy}`);

  fs.mkdirSync(VENDOR_DIR, { recursive: true });

  console.log(`Promsole ${VERSION}: descargando ${asset} desde GitHub...`);
  const sums = await download.fetchText(`${baseUrl}SHA256SUMS.txt`, agent);
  const expected = platformLib.expectedChecksum(sums, asset);

  const finalZip = path.join(VENDOR_DIR, asset);
  const partialZip = `${finalZip}.part`;
  try {
    await download.downloadFile(`${baseUrl}${asset}`, partialZip, agent);
    const actual = crypto.createHash('sha256').update(fs.readFileSync(partialZip)).digest('hex');
    if (actual !== expected) {
      throw new Error(`SHA256 incorrecto: esperado ${expected}, obtenido ${actual}`);
    }
    fs.renameSync(partialZip, finalZip);
  } catch (err) {
    try { fs.unlinkSync(partialZip); } catch { /* no importa */ }
    throw err;
  }
  console.log(`Promsole: SHA256 verificado (${expected}).`);

  console.log('Promsole: extrayendo la app en vendor/...');
  const plan = platformLib.extractionForPlatform(platform, finalZip, VENDOR_DIR);
  run(plan);

  if (plan.after) {
    for (const step of plan.after) {
      runOptional(step, 'no se pudo quitar la cuarentena de macOS; si la app no abre, ejecuta: '
        + `xattr -dr com.apple.quarantine "${platformLib.appPathForPlatform(platform, VENDOR_DIR)}"`);
    }
  }

  const appPath = platformLib.appPathForPlatform(platform, VENDOR_DIR);
  if (!fs.existsSync(appPath)) {
    throw new Error(`Tras extraer no apareció ${appPath}`);
  }
  console.log(`Promsole: lista en ${appPath}`);
}

function manualInstructions() {
  let asset = 'el zip de tu plataforma';
  try { asset = platformLib.assetForPlatform(process.platform, VERSION); } catch { /* no importa */ }
  return `Puedes descargar ${asset} a mano desde https://github.com/roydev-dw/promsole-releases/releases/tag/v${VERSION}, `
    + 'extraerlo y ejecutar la app directamente.';
}

if (require.main === module) {
  install().catch((err) => {
    console.error(`\nError al instalar Promsole: ${err.message}`);
    console.error(manualInstructions());
    process.exitCode = 1;
  });
}

module.exports = { install, manualInstructions };
