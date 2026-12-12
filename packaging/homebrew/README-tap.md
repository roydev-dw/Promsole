# Tap de Homebrew para Void

Cask: `Casks/void-rift.rb`. Instalación:

```sh
brew install --cask roydev-dw/tap/void-rift
```

Tras publicar un release `vX.Y.Z`, actualiza el cask desde el repo de Void:

```sh
scripts/update-cask.sh X.Y.Z /ruta/a/homebrew-tap
```

El script descarga el zip del release, calcula el sha256, reescribe el cask y
muestra el diff. No hace push: revisa y commitea `Casks/void-rift.rb` en este tap.

## Renombre desde Promsole

El cask antes se llamaba `promsole`. El script también deja
`cask_renames.json` con `{"promsole": "void-rift"}` y elimina
`Casks/promsole.rb`; así `brew update && brew upgrade` migra solo las
instalaciones existentes. Commitea ambos cambios junto con el cask nuevo.
