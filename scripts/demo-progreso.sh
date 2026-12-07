#!/usr/bin/env bash
# Demo de progreso OSC 9;4 (ConEmu / Windows Terminal) para la barra lateral:
# sube hasta 60 % y se queda en curso 30 s.

for n in 0 10 20 30 40 50 60; do
  printf '\e]9;4;1;%d\a' "$n"
  printf 'Procesando… %d%%\n' "$n"
  sleep 0.2
done
sleep 30
printf '\e]9;4;0\a'
