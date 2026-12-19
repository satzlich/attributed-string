#!/bin/sh
set -eu

cd -P "$(dirname "$0")/.."
exec cargo doc --no-deps
# exec cargo doc --no-deps --document-private-items
