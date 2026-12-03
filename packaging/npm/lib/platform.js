'use strict';

/**
 * Funciones puras (sin E/S) para decidir qué asset descargar, cómo extraerlo
 * y cómo lanzar la app según la plataforma. Las usan install.js y
 * bin/promsole.js, y se prueban en test/platform.test.js.
 */

const path = require('node:path');

const RELEASE_BASE = 'https://github.com/roydev-dw/promsole-releases/releases/download';

function releaseUrl(version, assetName) {
  return `${RELEASE_BASE}/v${version}/${assetName}`;
}

function assertSupported(platform) {
  if (platform !== 'darwin' && platform !== 'win32') {
    throw new Error(
      `Plataforma no soportada: ${platform}. Promsole se distribuye sólo para macOS (darwin) y Windows (win32).`,
    );
  }
}

function assetForPlatform(platform, version) {
  assertSupported(platform);
  return platform === 'darwin'
    ? `Promsole-${version}-macos.zip`
    : `Promsole-${version}-windows-x64.zip`;
}

function appPathForPlatform(platform, vendorDir) {
  assertSupported(platform);
  return platform === 'darwin'
    ? path.join(vendorDir, 'Promsole.app')
    : path.join(vendorDir, 'promsole.exe');
}

function psQuote(value) {
  return String(value).replace(/'/g, "''");
}

/**
 * Plan de extracción: { command, args, fallback?, after? }.
 * No ejecuta nada: install.js se encarga de ejecutar el plan.
 */
function extractionForPlatform(platform, zipPath, vendorDir) {
  assertSupported(platform);
  if (platform === 'darwin') {
    return {
      command: 'ditto',
      args: ['-x', '-k', zipPath, vendorDir],
      after: [{
        command: 'xattr',
        args: ['-dr', 'com.apple.quarantine', appPathForPlatform('darwin', vendorDir)],
        optional: true,
      }],
    };
  }
  return {
    command: 'tar',
    args: ['-xf', zipPath, '-C', vendorDir],
    fallback: {
      command: 'powershell.exe',
      args: [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        `Expand-Archive -LiteralPath '${psQuote(zipPath)}' -DestinationPath '${psQuote(vendorDir)}' -Force`,
      ],
    },
  };
}

/** Plan de arranque: { command, args, options }. */
function launchForPlatform(platform, appPath, userArgs = []) {
  assertSupported(platform);
  const args = Array.isArray(userArgs) ? [...userArgs] : [];
  if (platform === 'darwin') {
    return {
      command: 'open',
      args: args.length ? ['-a', appPath, '--args', ...args] : ['-a', appPath],
      options: { detached: true, stdio: 'ignore' },
    };
  }
  return {
    command: appPath,
    args,
    options: { detached: true, stdio: 'ignore', windowsHide: true },
  };
}

/** Busca la suma de un asset en un SHA256SUMS.txt con formato GNU coreutils. */
function expectedChecksum(sumsText, assetName) {
  for (const line of String(sumsText).split(/\r?\n/)) {
    const match = line.match(/^\s*([0-9a-fA-F]{64})\s+\*?(\S+)\s*$/);
    if (match && match[2] === assetName) return match[1].toLowerCase();
  }
  throw new Error(`No hay suma SHA256 para ${assetName} en SHA256SUMS.txt`);
}

module.exports = {
  RELEASE_BASE,
  releaseUrl,
  assertSupported,
  assetForPlatform,
  appPathForPlatform,
  extractionForPlatform,
  launchForPlatform,
  expectedChecksum,
  psQuote,
};
