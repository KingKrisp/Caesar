#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/bin:$PATH"
mkdir -p target
if [[ ! -f thirdparty/mupdf/build/release/libmupdf.a ]]; then
    curl -fLsS https://casper.mupdf.com/downloads/archive/mupdf-1.27.0-source.tar.gz -o target/mu.tgz
    tar -xzf target/mu.tgz --strip-components 1 -C thirdparty/mupdf
    make -C thirdparty/mupdf -j6 build=release USE_SYSTEM_HARFBUZZ=no libs
fi
(cd mupdf_wrapper && ./build.sh)
export LIBRARY_PATH="$PWD/thirdparty/mupdf/build/release:$(brew --prefix)/lib"
cargo build --release -p emulator
[[ -d '../Simulator Data' ]] || python3 scripts/seed-clara.py
mkdir -p ../Runtime
cp target/release/plato-emulator ../Runtime/Caesar.new
mv ../Runtime/Caesar.new ../Runtime/Caesar
