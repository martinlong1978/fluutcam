#!/bin/sh
# Builds the checkers of Grbl and grblHAL for the interpreter tests. For CI
# only: it downloads their source, at pinned commits, into the folder given,
# and builds there. Nothing of them goes into this repository or into
# FluutCAM. Grbl and grblHAL are under the GPL version 3 or later, which
# allows anyone to build and run them; their terms reach what is distributed,
# and nothing built here is.
#
#   build.sh <work folder>
set -eu

here=$(cd "$(dirname "$0")" && pwd)
work=$1
mkdir -p "$work"
work=$(cd "$work" && pwd)

GRBL=40eb439bf2afc4c6f3003836c396e183ba72c45b          # gnea/grbl v1.1h.20190825
SIMULATOR=e95f5c0982898d501623046c4dbae8152d2c744a     # grblHAL/Simulator
# The Simulator commit pins its grblHAL core submodule to
# c08167df5d4482527ae7d855010e69193aec28bf.

fetch() { # folder, address, commit
  git init -q "$1"
  git -C "$1" fetch -q --depth 1 "$2" "$3"
  git -C "$1" checkout -q FETCH_HEAD
  test "$(git -C "$1" rev-parse HEAD)" = "$3"
}

fetch "$work/grbl" https://github.com/gnea/grbl "$GRBL"
mkdir -p "$work/grbl-build"
for f in gcode motion_control nuts_bolts protocol; do
  gcc -O1 -c -w -I"$here/fake" -I"$work/grbl/grbl" "$work/grbl/grbl/$f.c" -o "$work/grbl-build/$f.o"
done
gcc -O1 -c -Wall -I"$here/fake" -I"$work/grbl/grbl" "$here/grbl_harness.c" -o "$work/grbl-build/harness.o"
gcc -O1 -c -w "$here/grbl_stubs.c" -o "$work/grbl-build/stubs.o"
gcc "$work"/grbl-build/*.o -Wl,--wrap=mc_dwell -lm -o "$work/grbl-check"

fetch "$work/sim" https://github.com/grblHAL/Simulator "$SIMULATOR"
git -C "$work/sim" submodule update -q --init --depth 1
# -std=c11: newer C libraries declare a powr() that the core also has.
flags="-std=c11 -D_DEFAULT_SOURCE -fcommon -w -g"
for axes in 3 4; do
  gcc $flags -c -DN_AXIS=$axes -DF_CPU=16000000 -DPLATFORM_LINUX \
    -I"$work/sim/src" -I"$work/sim/src/grbl" "$here/grblhal_harness.c" -o "$work/harness-$axes.o"
  # A static library for CMake's compiler test: the harness does not link alone.
  cmake -S "$work/sim" -B "$work/sim-build-$axes" -DCMAKE_C_FLAGS="$flags -DN_AXIS=$axes" \
    -DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY \
    -DCMAKE_EXE_LINKER_FLAGS="$work/harness-$axes.o -Wl,--wrap=driver_init,--wrap=plan_buffer_line,--wrap=delay_sec,--wrap=gc_execute_block" \
    > /dev/null
  cmake --build "$work/sim-build-$axes" --target grblHAL_validator -j4
  cp "$work/sim-build-$axes/grblHAL_validator" "$work/grblhal-check-$axes"
done
