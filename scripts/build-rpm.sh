#!/usr/bin/env bash
# Packs the source, including the git-ignored config.json, and builds the RPM.
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ ! -f config.json ]]; then
  echo "config.json is missing: copy config.example.json to config.json and fill it in" >&2
  exit 1
fi
command -v rpmbuild >/dev/null || { echo "rpmbuild is missing: sudo dnf install rpm-build" >&2; exit 1; }
command -v cargo >/dev/null || source "$HOME/.cargo/env"

name=warren-tunnels
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
sources=$(rpm --eval '%{_sourcedir}')

mkdir -p "$sources"
tar --create --gzip \
  --file "$sources/$name-$version.tar.gz" \
  --exclude=./target --exclude=./.git \
  --transform "s,^\.,$name-$version," \
  .

# Reuse compiled dependencies between RPM builds instead of starting from scratch.
export CARGO_TARGET_DIR="$PWD/target/rpm"
rpmbuild -bb --define "pkg_version $version" "packaging/$name.spec"

echo
echo "Built:"
ls "$(rpm --eval '%{_rpmdir}')"/*/"$name-$version-"*.rpm
