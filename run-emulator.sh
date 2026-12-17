#!/bin/sh
set -eu
cd "$(dirname "$0")"
./scripts/build-clara.sh
open "../../Kobo Clara HD Simulator/Kobo Clara HD Simulator.app"
