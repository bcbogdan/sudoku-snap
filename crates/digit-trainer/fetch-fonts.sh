#!/bin/sh
# Downloads the fonts in fonts.tsv from Google Fonts and verifies them.
# Usage: fetch-fonts.sh <directory>
set -eu
list="$(cd "$(dirname "$0")" && pwd)/fonts.tsv"
commit=d50d12f162efc7bde4ce60f64b03949c56c9f317
mkdir -p "$1"
cd "$1"
tab="$(printf '\t')"
while IFS="$tab" read -r _use path sum _licence; do
  file="${path##*/}"
  if ! [ -f "$file" ]; then
    url="$(printf '%s' "$path" | sed 's/\[/%5B/g; s/\]/%5D/g; s/,/%2C/g')"
    curl -fsS -o "$file.part" "https://raw.githubusercontent.com/google/fonts/$commit/$url"
    mv "$file.part" "$file"
  fi
  echo "$sum  $file" | sha256sum -c --quiet -
done < "$list"
echo "Fonts are ready in $1"
