#!/usr/bin/env bash
# Builds the iPhone and iPad app into target/ios: the game as a static library, the Swift app in crates/app/ios and
# game_data.pak as a file in it. Needs Xcode, xcodegen and the aarch64-apple-ios Rust target.
#
#   scripts/ios.sh             a device build; signed when LAST_HARVEST_TEAM is set
#   scripts/ios.sh --install   also installs and starts it on the connected device LAST_HARVEST_DEVICE names
#   scripts/ios.sh --sim       a simulator build, never signed
#
# LAST_HARVEST_TEAM is the Apple developer team's ID. LAST_HARVEST_VERSION (a tag, such as v1.2.3) gives the app's
# version, LAST_HARVEST_BUILD_NUMBER its build number, and LAST_HARVEST_FEATURES adds cargo features, such as store.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib/target.sh
. scripts/lib/icon.sh
target=aarch64-apple-ios sdk=iphoneos
if [ "${1:-}" = --sim ]; then
  target=aarch64-apple-ios-sim sdk=iphonesimulator
fi
out="$PWD/target/ios"
stage="$out/stage"
rm -rf "$stage"
icons="$stage/Assets.xcassets/AppIcon.appiconset"
mkdir -p "$stage/lib" "$icons"

cargo run -q -p last-harvest-pack
cp target/game_data.pak "$stage/"
IPHONEOS_DEPLOYMENT_TARGET=16.0 cargo rustc --release --target "$target" -p last-harvest --lib --crate-type staticlib \
  --no-default-features ${LAST_HARVEST_FEATURES:+--features "$LAST_HARVEST_FEATURES"}
cp "$bin/$target/release/liblast_harvest.a" "$stage/lib/"

# The App Store refuses an icon with an alpha channel, which JPEG drops.
icon game-512.png "$stage/icon.png"
sips -s format jpeg -s formatOptions best -z 1024 1024 "$stage/icon.png" --out "$stage/icon.jpg" >/dev/null
sips -s format png "$stage/icon.jpg" --out "$icons/icon.png" >/dev/null
echo '{"images":[{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' >"$icons/Contents.json"
echo '{"info":{"author":"xcode","version":1}}' >"$stage/Assets.xcassets/Contents.json"

export LH_SOURCES="$PWD/crates/app/ios/Sources" LH_STAGE="$stage" LH_BUILD_NUMBER="${LAST_HARVEST_BUILD_NUMBER:-1}" LH_MARKETING_VERSION=0.0.0
if [[ "${LAST_HARVEST_VERSION:-}" =~ ^v?([0-9]+\.[0-9]+\.[0-9]+) ]]; then
  LH_MARKETING_VERSION="${BASH_REMATCH[1]}"
fi
xcodegen generate --quiet --spec crates/app/ios/project.yml --project "$out" --project-root crates/app/ios
sign=(CODE_SIGNING_ALLOWED=NO)
if [ "$sdk" = iphoneos ] && [ -n "${LAST_HARVEST_TEAM:-}" ]; then
  sign=(DEVELOPMENT_TEAM="$LAST_HARVEST_TEAM" -allowProvisioningUpdates)
fi
xcodebuild -quiet -project "$out/LastHarvest.xcodeproj" -scheme LastHarvest -configuration Release -sdk "$sdk" \
  -derivedDataPath "$out/build" "${sign[@]}" build
app="$out/build/Build/Products/Release-$sdk/Last Harvest.app"
echo "built $app"
if [ "${1:-}" = --install ]; then
  xcrun devicectl device install app --device "$LAST_HARVEST_DEVICE" "$app"
  xcrun devicectl device process launch --device "$LAST_HARVEST_DEVICE" com.kylejameswalker.lastharvest
fi
