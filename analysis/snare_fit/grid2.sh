#!/bin/bash
# usage: FULL=1 grid2.sh OUTROOT "NAME:ENV..." ... (rolls only, candidate base)
root=$1; shift; mkdir -p $root
B="SD_ROLL_ONLY=1 SD_R_USUAL=0.15 SD_LISTENER_THETA=0.2618 SD_ROLL=23 SD_BUZZ_SPEED_SCALE=1.5 SD_BUZZ_FORCE=3 SD_BUZZ_VAR=0.5"
[ -n "$FULL" ] && B="SD_FULL=1 $B"
for spec in "$@"; do n=${spec%%:*}; e=${spec#*:}; echo "env $B $e /home/user/physical-percussion/target/release/sd_measure --wav $root/$n > $root/$n.log 2>&1"; done | xargs -P 4 -I{} sh -c "{}"
