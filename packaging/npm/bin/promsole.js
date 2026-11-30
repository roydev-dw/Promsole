#!/usr/bin/env node
'use strict';

/**
 * CLI: abre la app sin bloquear la terminal. Si todavía no está descargada,
 * ejecuta install.js antes de abrirla (útil con pnpm 10, que puede no correr
 * el postinstall de un paquete global sin aprobación previa).
 */

const fs = require('node:fs');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');

const pkg = require('../package.json');
const { appPathForPlatform, launchForPlatform } = require('../lib/platform');

const args = process.argv.slice(2);

if (args.includes('--version')) {
  console.log(pkg.version);
  process.exit(0);
}

const vendorDir = path.join(__dirname, '..', 'vendor');
let appPath;
try {
  appPath = appPathForPlatform(process.platform, vendorDir);
} catch (err) {
  console.error(`Error: ${err.message}`);
  process.exit(1);
}

if (!fs.existsSync(appPath)) {
  console.log('Promsole: la app aún no está descargada; descargándola ahora...');
  const result = spawnSync(process.execPath, [path.join(__dirname, '..', 'install.js')], {
    stdio: 'inherit',
  });
  if (result.error) {
    console.error(`No se pudo iniciar la descarga: ${result.error.message}`);
    process.exit(1);
  }
  if (result.status !== 0) {
    console.error('La descarga falló. Mira las instrucciones anteriores para instalar a mano.');
    process.exit(result.status || 1);
  }
  if (!fs.existsSync(appPath)) {
    console.error(`Tras la descarga no apareció ${appPath}.`);
    process.exit(1);
  }
}

let plan;
try {
  plan = launchForPlatform(process.platform, appPath, args);
} catch (err) {
  console.error(`Error: ${err.message}`);
  process.exit(1);
}

const child = spawn(plan.command, plan.args, plan.options);
child.once('error', (err) => {
  console.error(`No se pudo abrir Promsole: ${err.message}`);
  process.exitCode = 1;
});
child.unref();
