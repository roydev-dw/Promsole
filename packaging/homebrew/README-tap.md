# Tap de Homebrew para Promsole

Cask: `Casks/promsole.rb`. Instalación:

```sh
brew install --cask roydev-dw/tap/promsole
```

Tras publicar un release `vX.Y.Z`, actualiza el cask desde el repo de Promsole:

```sh
scripts/update-cask.sh X.Y.Z /ruta/a/homebrew-tap
```

El script descarga el zip del release, calcula el sha256, reescribe el cask y
muestra el diff. No hace push: revisa y commitea `Casks/promsole.rb` en este tap.
