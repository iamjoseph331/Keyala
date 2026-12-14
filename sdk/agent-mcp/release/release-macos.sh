#!/usr/bin/env bash
# Build, sign, notarize and package keyala-agent for macOS (arm64 + x86_64 universal binary).
# Run by the person who holds the Developer ID certificate, on their own Mac. Nothing here reads or
# stores credentials: codesign uses the certificate in your login Keychain, and notarytool uses a
# profile you saved once with `xcrun notarytool store-credentials`.
#
#   KEYALA_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
#   KEYALA_NOTARY_PROFILE=keyala-notary \
#   sdk/agent-mcp/release/release-macos.sh
#
# KEYALA_UNSIGNED=1 builds and packages without signing (for testing this script only; never release it).
# Output in sdk/agent-mcp/dist/: keyala-agent (signed), the release tarball, its .sha256, and the
# Homebrew cask with the version and checksum filled in.
set -euo pipefail

cd "$(dirname "$0")/.."
IDENTIFIER=io.keyala.agent
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARBALL=keyala-agent-$VERSION-macos-universal.tar.gz
# macOS rust-objcopy needs the matching toolchain's libLLVM when stripping.
rust_lib="$(rustc --print sysroot)/lib"
DIST=dist
if [[ "${KEYALA_UNSIGNED:-}" == 1 ]]; then DIST=dist/unsigned; fi
rm -rf "$DIST" && mkdir -p "$DIST"

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  DYLD_LIBRARY_PATH="$rust_lib${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}" \
    cargo build --release --locked --target "$t"
done
lipo -create -output "$DIST/keyala-agent" \
  target/aarch64-apple-darwin/release/keyala-agent target/x86_64-apple-darwin/release/keyala-agent
lipo -info "$DIST/keyala-agent"

if [[ "${KEYALA_UNSIGNED:-}" == 1 ]]; then
  echo "WARNING: unsigned build. The Keychain item would not be tied to it (gate G2). Do not release." >&2
else
  : "${KEYALA_SIGN_IDENTITY:?set KEYALA_SIGN_IDENTITY to your Developer ID Application identity}"
  : "${KEYALA_NOTARY_PROFILE:?set KEYALA_NOTARY_PROFILE to the profile saved with notarytool store-credentials}"
  # Hardened runtime and a secure timestamp are required for notarization. The identifier is part of the
  # designated requirement that the Keychain item trusts, so it must never change between releases.
  codesign --force --sign "$KEYALA_SIGN_IDENTITY" --options runtime --timestamp \
    --identifier "$IDENTIFIER" "$DIST/keyala-agent"
  codesign --verify --strict --verbose=2 "$DIST/keyala-agent"
  codesign -d --requirements - "$DIST/keyala-agent" 2>&1 | grep designated

  ditto -c -k "$DIST/keyala-agent" "$DIST/notarize.zip"
  xcrun notarytool submit "$DIST/notarize.zip" --keychain-profile "$KEYALA_NOTARY_PROFILE" --wait \
    | tee "$DIST/notarize.log"
  grep -q "status: Accepted" "$DIST/notarize.log" || { echo "notarization was not accepted" >&2; exit 1; }
  rm "$DIST/notarize.zip"
  # A bare executable cannot be stapled; Gatekeeper checks the notarization ticket online.
  spctl --assess --type install -vv "$DIST/keyala-agent" || true
fi

tar -czf "$DIST/$TARBALL" -C "$DIST" keyala-agent
SHA=$(shasum -a 256 "$DIST/$TARBALL" | cut -d' ' -f1)
echo "$SHA  $TARBALL" > "$DIST/$TARBALL.sha256"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHA256@/$SHA/g" release/keyala-agent.rb.in > "$DIST/keyala-agent.rb"
ruby -c "$DIST/keyala-agent.rb"
if [[ "${KEYALA_UNSIGNED:-}" == 1 ]]; then
  echo "Unsigned test artifacts only: $DIST"
  exit 0
fi

cat <<EOF

Built keyala-agent $VERSION
  $DIST/$TARBALL
  sha256 $SHA

Publish (after checking the build):
  gh release create keyala-agent-v$VERSION --target $(git rev-parse HEAD) --title "keyala-agent $VERSION" \\
    --notes "macOS universal binary, Developer ID signed and notarized." \\
    $DIST/$TARBALL $DIST/$TARBALL.sha256
  cp "$DIST/keyala-agent.rb" "\${TAP_DIR:?set TAP_DIR to the iamjoseph331/homebrew-keyala checkout}/Casks/keyala-agent.rb"
EOF
