'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const {
  assetForPlatform,
  appPathForPlatform,
  extractionForPlatform,
  launchForPlatform,
  expectedChecksum,
  releaseUrl,
  psQuote,
} = require('../lib/platform');

const VENDOR = path.join('pkg', 'vendor');
const ZIP_MAC = path.join(VENDOR, 'Promsole-0.1.0-macos.zip');
const ZIP_WIN = path.join(VENDOR, 'Promsole-0.1.0-windows-x64.zip');

test('macOS: elige el zip universal y extrae con ditto', () => {
  assert.equal(assetForPlatform('darwin', '0.1.0'), 'Promsole-0.1.0-macos.zip');
  assert.equal(appPathForPlatform('darwin', VENDOR), path.join(VENDOR, 'Promsole.app'));
  const plan = extractionForPlatform('darwin', ZIP_MAC, VENDOR);
  assert.equal(plan.command, 'ditto');
  assert.deepEqual(plan.args, ['-x', '-k', ZIP_MAC, VENDOR]);
  assert.deepEqual(plan.after[0].args, ['-dr', 'com.apple.quarantine', path.join(VENDOR, 'Promsole.app')]);
});

test('Windows: elige el zip x64 y extrae con tar.exe', () => {
  assert.equal(assetForPlatform('win32', '0.1.0'), 'Promsole-0.1.0-windows-x64.zip');
  assert.equal(appPathForPlatform('win32', VENDOR), path.join(VENDOR, 'promsole.exe'));
  const plan = extractionForPlatform('win32', ZIP_WIN, VENDOR);
  assert.equal(plan.command, 'tar');
  assert.deepEqual(plan.args, ['-xf', ZIP_WIN, '-C', VENDOR]);
  assert.equal(plan.after, undefined);
});

test('Windows: fallback a PowerShell Expand-Archive con rutas citadas', () => {
  const plan = extractionForPlatform('win32', ZIP_WIN, VENDOR);
  assert.equal(plan.fallback.command, 'powershell.exe');
  assert.equal(plan.fallback.args[0], '-NoProfile');
  assert.match(plan.fallback.args[3], /^Expand-Archive -LiteralPath '.*' -DestinationPath '.*' -Force$/);
  assert.equal(psQuote("C:\\O'Brien\\x"), "C:\\O''Brien\\x");
});

test('arranque: macOS usa open -a con --args y Windows spawn detached', () => {
  const mac = launchForPlatform('darwin', path.join(VENDOR, 'Promsole.app'), ['--run', 'ls']);
  assert.equal(mac.command, 'open');
  assert.deepEqual(mac.args, ['-a', path.join(VENDOR, 'Promsole.app'), '--args', '--run', 'ls']);
  assert.equal(mac.options.detached, true);

  const win = launchForPlatform('win32', path.join(VENDOR, 'promsole.exe'), ['--run', 'ls']);
  assert.equal(win.command, path.join(VENDOR, 'promsole.exe'));
  assert.deepEqual(win.args, ['--run', 'ls']);
  assert.deepEqual(win.options, { detached: true, stdio: 'ignore', windowsHide: true });
});

test('expectedChecksum tolera CRLF y encuentra el asset correcto', () => {
  const sums = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  Promsole-0.1.0-macos.zip\r\n'
    + 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  Promsole-0.1.0-windows-x64.zip\r\n';
  assert.equal(expectedChecksum(sums, 'Promsole-0.1.0-macos.zip'), 'a'.repeat(64));
  assert.equal(expectedChecksum(sums, 'Promsole-0.1.0-windows-x64.zip'), 'b'.repeat(64));
  assert.throws(() => expectedChecksum(sums, 'otro.zip'), /No hay suma SHA256/);
});

test('URL del release y plataformas no soportadas', () => {
  assert.equal(
    releaseUrl('0.1.0', 'SHA256SUMS.txt'),
    'https://github.com/roydev-dw/promsole-releases/releases/download/v0.1.0/SHA256SUMS.txt',
  );
  assert.throws(() => assetForPlatform('linux', '0.1.0'), /Plataforma no soportada/);
  assert.throws(() => extractionForPlatform('linux', 'x', VENDOR), /Plataforma no soportada/);
});
