#!/bin/bash
cd /home/user/physical-percussion; R=./target/release/sd_measure
run(){ env SD_FULL=1 SD_LISTENER_THETA=$1 SD_R_USUAL=$2 timeout 1200 $R --wav /tmp/T_$3_$2 > /tmp/T_$3_$2.log 2>&1; }
for r in 0.2 0.3 0.4; do
  run 0.5236 $r 30 & run 0.7854 $r 45 & run 1.0472 $r 60 & wait
done
echo done
