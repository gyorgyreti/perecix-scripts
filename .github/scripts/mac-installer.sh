#!/usr/bin/env bash
# Makes the Mac's installer, one for both kinds of Mac, and the package installed copies update from.
#
#   mac-installer.sh                    builds them, signed only for trials. app/node_modules has to be there
#   mac-installer.sh --sign <.tar.gz>   signs the app that has been built so, and packs it again. It needs only the Mac's own tools
#
# macOS remembers by the app's signature what the user has allowed to it. So every version is signed with the same certificate
# of our own: MAC_CERTIFICATE (a .p12 in base64) and MAC_CERTIFICATE_PASSWORD. With a trial signature the permissions would have
# to be given again after every update.
set -euo pipefail
fail() { echo "::error title=Mac installer::$1"; exit 1; }
name=perecix-scripts title="Perecix Scripts" both=target/universal-apple-darwin/release out=target/mac
rm -rf "$out"; mkdir -p "$out/disk"
app="$out/disk/$title.app"
if [ "${1:-}" = --sign ]; then
  [ -n "${MAC_CERTIFICATE:-}" ] || fail "MAC_CERTIFICATE is missing"
  known=$(cat .github/mac-certificate.sha1)
  tar -xzf "$2" -C "$out/disk"
  # A keychain and a home folder only for this, so the user's own keychains are neither changed nor asked for.
  safe=$(mktemp -d); chain=$safe/signing.keychain-db; pass=$(openssl rand -hex 16)
  trap 'HOME=$safe security delete-keychain "$chain" 2> /dev/null || true; rm -rf "$safe"' EXIT
  mkdir -p "$safe/Library/Preferences"
  base64 -d <<< "$MAC_CERTIFICATE" > "$safe/c.p12"
  HOME=$safe security create-keychain -p "$pass" "$chain"
  HOME=$safe security unlock-keychain -p "$pass" "$chain"
  HOME=$safe security set-keychain-settings "$chain"
  HOME=$safe security import "$safe/c.p12" -k "$chain" -P "${MAC_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign > /dev/null
  HOME=$safe security set-key-partition-list -S apple-tool:,apple: -s -k "$pass" "$chain" > /dev/null
  HOME=$safe security list-keychains -d user -s "$chain"
  rm "$safe/c.p12"
  unset MAC_CERTIFICATE MAC_CERTIFICATE_PASSWORD
else
  known=
  MACOSX_DEPLOYMENT_TARGET=$(jq -r .bundle.macOS.minimumSystemVersion app/src-tauri/tauri.conf.json); export MACOSX_DEPLOYMENT_TARGET
  (cd app && npm run build && node scripts/parts.mjs)
  # "tauri build" makes the two kinds one after the other. Side by side they take little longer than one: the last step of
  # each uses a single processor core.
  cargo build --locked --release -p $name --bins --features tauri/custom-protocol --target aarch64-apple-darwin --target x86_64-apple-darwin
  mkdir -p $both
  lipo -create -output $both/$name target/{aarch64,x86_64}-apple-darwin/release/$name
  for kind in arm64 x86_64; do
    [ "$(otool -arch $kind -l $both/$name | awk '$1 == "minos" || ($1 == "version" && v) {print $2; exit} /LC_VERSION_MIN_MACOSX/ {v=1}')" = "$MACOSX_DEPLOYMENT_TARGET" ] ||
      fail "the $kind part does not start on macOS $MACOSX_DEPLOYMENT_TARGET"
  done
  (cd app && npx tauri bundle --target universal-apple-darwin --bundles app --config src-tauri/mac-installer.json --no-sign)
  cp -R "$both/bundle/macos/$title.app" "$out/disk/"
fi

version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")
sign() { HOME=${safe:-$HOME} codesign --force --options runtime --timestamp=none --sign "${known:--}" ${chain:+--keychain "$chain"} "$@"; }
for program in uv perecix-scripts-mcp; do
  lipo "$app/Contents/MacOS/$program" -verify_arch arm64 x86_64 || fail "$program is not for both kinds of Mac"
  sign --identifier "hu.perecix.scripts.$program" "$app/Contents/MacOS/$program"
done
sign --entitlements app/src-tauri/entitlements.plist "$app"
codesign --verify --deep --strict "$app" || fail "its signature is not good"
if [ -n "$known" ]; then
  codesign -d -r- "$app" 2>&1 | grep -qiE "identifier \"hu.perecix.scripts\" and certificate (leaf|root) = H\"$known\"" || fail "it is not signed with the known certificate: $(codesign -d -r- "$app" 2>&1 | tail -1)"
fi
COPYFILE_DISABLE=1 tar -czf "$out/${title}_universal.app.tar.gz" -C "$out/disk" "$title.app"
ln -s /Applications "$out/disk/Applications"
# Now and then macOS does not let go of the disk image ("Resource busy"): then once more.
packed=
for _ in 1 2 3; do
  if hdiutil create -quiet -ov -volname "$title" -srcfolder "$out/disk" -fs HFS+ -format UDZO "$out/${title}_${version}_universal.dmg"; then packed=yes; break; fi
  sleep 10
done
[ -n "$packed" ] || fail "it could not be packed"
hdiutil verify -quiet "$out"/*.dmg || fail "the disk image is not good"
rm -rf "$out/disk"
