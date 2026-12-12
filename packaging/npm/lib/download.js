'use strict';

/**
 * Descarga por https siguiendo redirecciones, con soporte opcional de
 * HTTPS_PROXY mediante un túnel CONNECT. Sólo módulos del core de Node.
 */

const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const path = require('node:path');
const tls = require('node:tls');

const USER_AGENT = 'void-rift-npm-installer/0.1.0';
const MAX_REDIRECTS = 10;
const TIMEOUT_MS = 120000;
const REDIRECTS = [301, 302, 303, 307, 308];

class HttpsProxyAgent extends https.Agent {
  constructor(proxyUrl) {
    super({ keepAlive: false });
    this.proxy = new URL(proxyUrl);
  }

  createConnection(options, callback) {
    const proxy = this.proxy;
    const host = options.servername || options.host;
    const port = options.port || 443;
    const headers = { Host: `${host}:${port}` };
    if (proxy.username || proxy.password) {
      const auth = `${decodeURIComponent(proxy.username || '')}:${decodeURIComponent(proxy.password || '')}`;
      headers['Proxy-Authorization'] = `Basic ${Buffer.from(auth).toString('base64')}`;
    }

    const req = http.request({
      host: proxy.hostname,
      port: proxy.port || 80,
      method: 'CONNECT',
      path: `${host}:${port}`,
      headers,
    });

    let settled = false;
    const finish = (err, socket) => {
      if (settled) return;
      settled = true;
      callback(err, socket);
    };

    req.once('connect', (res, socket) => {
      if (res.statusCode !== 200) {
        socket.destroy();
        finish(new Error(`El proxy devolvió HTTP ${res.statusCode} al conectar con ${host}`));
        return;
      }
      const secure = tls.connect({ socket, servername: host });
      secure.once('secureConnect', () => finish(null, secure));
      secure.once('error', (err) => finish(err));
    });
    req.once('error', (err) => finish(err));
    req.setTimeout(TIMEOUT_MS, () => req.destroy(new Error('Timeout al conectar con el proxy')));
    req.end();
  }
}

function proxyFromEnv() {
  return process.env.HTTPS_PROXY || process.env.https_proxy || null;
}

function makeAgent() {
  const proxy = proxyFromEnv();
  return proxy ? new HttpsProxyAgent(proxy) : undefined;
}

function request(url, agent, redirectsLeft = MAX_REDIRECTS) {
  const parsed = new URL(url);
  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
    return Promise.reject(new Error(`Protocolo no soportado: ${parsed.protocol}`));
  }
  const transport = parsed.protocol === 'https:' ? https : http;
  const options = { headers: { 'User-Agent': USER_AGENT, Accept: '*/*' } };
  if (parsed.protocol === 'https:' && agent) options.agent = agent;

  return new Promise((resolve, reject) => {
    const req = transport.get(url, options, (res) => {
      if (REDIRECTS.includes(res.statusCode) && res.headers.location) {
        res.resume();
        if (redirectsLeft === 0) {
          reject(new Error('Demasiadas redirecciones al descargar desde GitHub'));
          return;
        }
        const next = new URL(res.headers.location, url).href;
        request(next, agent, redirectsLeft - 1).then(resolve, reject);
        return;
      }
      if (res.statusCode !== 200) {
        res.resume();
        reject(new Error(`HTTP ${res.statusCode} al descargar ${parsed.hostname}${parsed.pathname}`));
        return;
      }
      resolve(res);
    });
    req.once('error', reject);
    req.setTimeout(TIMEOUT_MS, () => req.destroy(new Error(`Timeout descargando ${parsed.hostname}${parsed.pathname}`)));
  });
}

async function fetchText(url, agent) {
  const res = await request(url, agent);
  const chunks = [];
  for await (const chunk of res) chunks.push(chunk);
  return Buffer.concat(chunks).toString('utf8');
}

async function downloadFile(url, dest, agent) {
  const res = await request(url, agent);
  await fs.promises.mkdir(path.dirname(dest), { recursive: true });
  await new Promise((resolve, reject) => {
    const out = fs.createWriteStream(dest);
    res.once('error', reject);
    out.once('error', reject);
    out.once('finish', resolve);
    res.pipe(out);
  });
}

module.exports = { fetchText, downloadFile, makeAgent, proxyFromEnv };
