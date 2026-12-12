#!/usr/bin/env bash
# Stamps a released desktop or handheld package with the channel its play stats report, so the copy uploaded to
# itch.io says `itch` without a second build. Writes <package>-<channel>.<ext> beside the original, with channel.txt
# next to the game (LastHarvest/ for desktops, last-harvest/ for the handheld tarball); the original is untouched.
#   scripts/channel.sh itch last-harvest-v1.2.3-windows-x86_64.zip
# Channels are lower-case letters, digits and dashes. The web zip needs no stamp: on itch.io's pages it says itch by
# itself. An APK can't be stamped; it reports the channel it was built with.
set -euo pipefail
channel="${1:-}"
package="${2:-}"
if [ -z "$channel" ] || [ -z "$package" ] || ! [[ "$channel" =~ ^[a-z0-9-]{1,24}$ ]]; then
  echo "usage: scripts/channel.sh <channel> <package.zip|package.tar.gz>" >&2
  exit 2
fi
package="$(cd "$(dirname "$package")" && pwd)/$(basename "$package")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
case "$package" in
  *.zip) unzip -q "$package" -d "$work"; ext=zip ;;
  *.tar.gz) tar -C "$work" -xzf "$package"; ext=tar.gz ;;
  *) echo "not a .zip or .tar.gz: $package" >&2; exit 2 ;;
esac
if [ -d "$work/LastHarvest" ]; then
  game="$work/LastHarvest"
elif [ -d "$work/last-harvest" ]; then
  game="$work/last-harvest"
else
  echo "no LastHarvest/ or last-harvest/ folder in $package" >&2
  exit 1
fi
printf '%s\n' "$channel" >"$game/channel.txt"
out="${package%."$ext"}-$channel.$ext"
rm -f "$out"
if [ "$ext" = zip ]; then
  (cd "$work" && zip -qry "$out" .)
else
  tar -C "$work" -czf "$out" .
fi
echo "stamped $out"
