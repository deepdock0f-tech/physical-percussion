#!/bin/bash
d=$1; shift; s=$1; shift; mkdir -p $d
env "$@" SD_ONLY=$s /home/user/physical-percussion/target/release/sd_measure --wav $d --vel 90 >/dev/null 2>&1
python3 /home/user/scratch/s2.py $d $s off | tail -n +2 | grep mod
