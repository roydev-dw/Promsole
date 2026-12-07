#!/usr/bin/env bash
# Demo para F2: imprime la salida de referencia del plan con colores ANSI.

set -euo pipefail

VERDE='\033[32m'
AMARILLO='\033[33m'
RESET='\033[0m'

printf "CONFIGURACIÓN\n"
sleep 0.3
printf "Puerto de dev: 5182\n"
printf "Puerto de preview: 4329\n"
printf "Prefijo de Tailwind: sms\n"
sleep 0.3
printf "RESULTADO\n"
sleep 0.3
printf "${VERDE}✓${RESET} Archivos creados en ../haddacloud-mfe-sms\n"
sleep 0.3
printf "${VERDE}✓${RESET} Configuración de Mongo → docs/mongo-config.json\n"
sleep 0.3
printf "${AMARILLO}◐${RESET} Instalando dependencias con pnpm · +49 packages\n"
sleep 0.3
printf "${AMARILLO}⚠${RESET} service_key está vacío\n"
printf "  Complétalo en docs/mongo-config.json antes de guardar.\n"

exit 0