#!/bin/bash
sz=$1
for T in 3 6 9; do for P in 2e-5 5e-5 1.5e-4; do
  d=/tmp/g_${sz}_${T}_${P}; mkdir -p $d
  echo "SD_FULL=1 SD_ONLY=$sz SD_WIRE_TENSION=$T SD_WIRE_PRELOAD=$P /home/user/physical-percussion/target/release/sd_measure --wav $d >/dev/null 2>&1"
done; done
