#!/bin/sh
# Downloads the adapter extensions of tools/package/bundled-extensions.txt
# for one target, checks the SHA-256 of each archive, and extracts each
# package to <output>/<package>. The packages go in the app: the client
# installs an adapter from there when the user sets up the status of a tool.
#
# The extensions of the Linux archive are static programs (musl): the
# target of a line is the target of the extension, not of the client.
#
# Usage: tools/package/fetch-extensions.sh <extension target> <output directory>
set -eu

target=$1
output=$2

list=$(dirname "$0")/bundled-extensions.txt
download=$(mktemp -d)
mkdir -p "$output"

checksum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

found=0
while read -r package version line_target sha256; do
  case "$package" in '' | '#'*) continue ;; esac
  [ "$line_target" = "$target" ] || continue
  found=1
  name=nomux-$package-$version-$target
  archive=$download/$name.tar.gz
  curl --fail --silent --show-error --location --output "$archive" \
    "https://github.com/nomux-sh/extensions/releases/download/$package@$version/$name.tar.gz"
  actual=$(checksum "$archive")
  if [ "$actual" != "$sha256" ]; then
    echo "fetch-extensions.sh: $name.tar.gz has the checksum $actual, not $sha256" >&2
    exit 1
  fi
  tar -xzf "$archive" -C "$download"
  rm -rf "${output:?}/$package"
  mv "$download/$name" "$output/$package"
  echo "bundled $output/$package" >&2
done <"$list"

rm -rf "$download"
if [ "$found" -eq 0 ]; then
  echo "fetch-extensions.sh: no extension for the target $target" >&2
  exit 1
fi
