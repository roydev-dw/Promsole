# void-rift

Publica la app de escritorio [Void](https://github.com/roydev-dw/void-rift-releases) como un comando de npm: `npm i -g void-rift` y ya tienes `void-rift` en tu PATH para abrir la terminal.

> Terminal moderna inspirada en Warp con estilo Neovim, para **macOS** y **Windows**. Hecha en Rust con egui.

## Instalación

Elige tu gestor:

```sh
npm i -g void-rift
pnpm add -g void-rift
yarn global add void-rift
bun add -g void-rift
```

Después abre la app con:

```sh
void-rift
void-rift --version   # imprime 0.1.0 sin abrir la app
```

Cualquier argumento que pases se reenvía a la app (`void-rift --run "ls"` funciona igual que en el binario).

## Qué hace

Este paquete no es una librería JS: es un instalador ligero, sin dependencias.

1. Descarga el zip de la plataforma desde el [release v0.1.0 de GitHub](https://github.com/roydev-dw/void-rift-releases/releases/tag/v0.1.0).
2. Verifica su SHA256 contra el `SHA256SUMS.txt` de ese mismo release.
3. Extrae la app en `vendor/` dentro del paquete (`Void.app` en macOS, `void-rift.exe` en Windows) y le quita la cuarentena en macOS.
4. El comando `void-rift` abre la app sin bloquear tu terminal.

Sigue redirecciones y respeta `HTTPS_PROXY` si lo tienes configurado. Si quieres saltarte la descarga (por ejemplo en CI), usa `VOID_SKIP_DOWNLOAD=1 npm i -g void-rift`; en ese caso el comando descargará la app la primera vez que lo ejecutes.

**Con pnpm 10:** pnpm bloquea los scripts de instalación de dependencias mientras no los apruebas (`pnpm approve-builds`). Si `postinstall` no corre al instalar el paquete global, no pasa nada: `void-rift` descarga la app en el primer uso. Si apruebas los scripts, la descarga ya viene hecha.

Si la descarga falla, el instalador te dice cómo bajar el zip a mano desde la página de releases.

## Aviso: app no firmada

La app se firma de forma *ad-hoc*, sin certificado de Apple ni de Microsoft:

- En **Windows**, SmartScreen puede avisarte. Elige **Más información → Ejecutar de todas formas**.
- En **macOS**, si la abras descargándola a mano, quizá tengas que ir a **Configuración del sistema → Seguridad y privacidad**. La instalación por npm ya le quita el atributo de cuarentena.

## Enlaces

- Descargas e issues: https://github.com/roydev-dw/void-rift-releases
- Releases: https://github.com/roydev-dw/void-rift-releases/releases
- Licencia: MIT (ver [LICENSE](LICENSE)).
