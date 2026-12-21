#!/bin/bash
d=/tmp/sc_$1; shift; mkdir -p $d
env "$@" /home/user/physical-percussion/target/release/sd_measure --wav $d --vel 90 >/dev/null 2>&1
echo "== $d $@"; echo off; ROOM=0.5 python3 /home/user/scratch/hfoff.py $d | grep -v ref | tail -3; echo on; ROOM=0.5 python3 /home/user/scratch/hf.py $d | grep -v ref | tail -3
