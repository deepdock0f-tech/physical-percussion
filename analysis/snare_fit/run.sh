#!/bin/bash
# usage: run.sh DIR sizes ENV...
d=$1; shift; s=$1; shift; mkdir -p $d
env "$@" SD_ONLY=$s /home/user/physical-percussion/target/release/sd_measure --wav $d --vel 90 2>&1 | grep "snares on" 
