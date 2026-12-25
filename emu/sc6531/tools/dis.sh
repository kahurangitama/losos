#!/bin/bash
# usage: dis.sh <bin> <base> <start> <stop> [thumb]   (addresses absolute)
B=$1; BASE=$(($2)); S=$(($3)); E=$(($4)); M=${5:-thumb}
if [ "$M" = thumb ]; then MM="-Mforce-thumb"; else MM=""; fi
arm-none-eabi-objdump -D -b binary -marm $MM --adjust-vma=$BASE --start-address=$S --stop-address=$E $B | tail -n +8
