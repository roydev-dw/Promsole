#!/usr/bin/env bash
# Demo del modo estructurado: imprime la salida de referencia con colores ANSI.
# Uso: demo-estructurado.sh [--en-curso]
#   --en-curso  omite el hint final y se queda esperando (sleep 60) para ver el bloque en ejecución.

set -euo pipefail

EN_CURSO=0
if [[ "${1:-}" == "--en-curso" ]]; then
  EN_CURSO=1
fi

VERDE='\033[32m'
AMARILLO='\033[33m'
RESET='\033[0m'

printf "CONFIGURACIÓN\n"
sleep 0.3
printf "Puerto de dev: 5182\n"
printf "Puerto de preview: 4329\n"
printf "Prefijo de Tailwind: sms\n"
printf "service_key (Mongo):\n"
printf "loadingStage (Mongo): 2 (por defecto)\n"
sleep 0.3
printf "RESULTADO\n"
sleep 0.3
printf "${VERDE}✓${RESET} Archivos creados en ../haddacloud-mfe-cli/haddacloud-mfe-sms\n"
sleep 0.3
printf "${VERDE}✓${RESET} Configuración de Mongo → docs/mongo-config.json\n"
sleep 0.3
printf "${VERDE}✓${RESET} Manifiestos de Kubernetes → docs/k8s (dev y prod)\n"
sleep 0.3
printf "${AMARILLO}◌${RESET} Instalando dependencias con pnpm · +49 packages\n"
sleep 0.3
printf "${AMARILLO}⚠${RESET} service_key está vacío\n"
printf "  Complétalo en docs/mongo-config.json antes de guardar el documento en Mongo.\n"

if [[ "$EN_CURSO" -eq 1 ]]; then
  sleep 60
  exit 0
fi

sleep 0.3
printf "\npnpm 11.20.0 → 12.26.0 disponible\n"
printf "Ejecuta \"pnpm self-update\" para actualizar\n"

exit 0
