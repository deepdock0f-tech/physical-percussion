#!/bin/bash
# sc.sh NAME ENV... : run on all sizes, print jag + s2 rows (mod only)
d=/tmp/sc_$1; shift; mkdir -p $d
env "$@" /home/user/physical-percussion/target/release/sd_measure --wav $d --vel 90 2>&1 | grep -o "snares on.*CPU [0-9]*" | tr '\n' ' '; echo
python3 /home/user/scratch/mod.py $d | tail -1
python3 /home/user/scratch/s2.py $d | grep mod
