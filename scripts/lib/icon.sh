#!/usr/bin/env bash
# icon NAME TO: copies an icon from the private art, or a placeholder without it.
icon() {
  if [ -f "assets/private/icons/$1" ]; then
    cp "assets/private/icons/$1" "$2"
  else
    echo "no assets/private/icons/$1: using a placeholder" >&2
    cp crates/game/placeholder/icon_scarecrow.png "$2"
  fi
}
