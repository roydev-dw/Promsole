# Bucket de Scoop para Void

Este bucket contiene el manifest de [Void](https://github.com/roydev-dw/void-rift-releases), una terminal de bloques simple para el día a día, inspirada en Warp.

Para instalarlo:

```powershell
scoop bucket add roydev-dw https://github.com/roydev-dw/scoop-bucket
scoop install roydev-dw/void-rift
```

Para actualizarlo después:

```powershell
scoop update void-rift
```

## Si tenías Promsole

El manifest `promsole` se mantiene como transición: instala el mismo zip de Void
y conserva el comando `promsole` como alias, así `scoop update promsole` te
mueve a Void. Cuando quieras cambiar del todo:

```powershell
scoop uninstall promsole; scoop install void-rift
```
