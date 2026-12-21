#!/bin/bash
# lt.sh NAME ENV... : light design, all sizes
d=/tmp/lt_$1; shift; mkdir -p $d
env SD_WIRE_NODES=6 SD_WIRE_SAMPLES=6 SD_WIRE_FMAX=2500 SD_CARRY_FMAX=2500 SD_BATTER_FMAX=4000 "$@" /home/user/physical-percussion/target/release/sd_measure --wav $d --vel 90 2>&1 | grep -o "snares on.*CPU [0-9]*" | sed 's/peak.*CPU/CPU/' | tr '\n' ' '; echo
echo "== $@"; ROOM=0.5 python3 /home/user/scratch/hf.py $d | grep -v ref | tail -3
ROOM=0.5 python3 /home/user/scratch/att.py on $d | grep -v ref | tail -3
ROOM=0.5 python3 /home/user/scratch/s2.py $d | grep mod
