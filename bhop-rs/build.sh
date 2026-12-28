#!/bin/sh
# Builds Bhop.app and puts it in the folder above this one.
set -eu
cd "$(dirname "$0")"
if [ -f "$HOME/.cargo/env" ]; then . "$HOME/.cargo/env"; fi

# Only the app that gets replaced has to be closed.
if pgrep -qf "^$(cd .. && pwd)/Bhop.app/Contents/MacOS/Bhop"; then
    echo "Bhop is running. Quit it first (red button or Cmd+Q), then run this again."
    exit 1
fi

# Error messages name source files. This leaves your own folder names out of them.
RUSTFLAGS="--remap-path-prefix=$HOME=~" MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release

new=target/Bhop.app
rm -rf "$new"
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp target/release/bhop "$new/Contents/MacOS/Bhop"
cp app/Info.plist "$new/Contents/Info.plist"
cp app/AppIcon.icns app/Licenses.txt "$new/Contents/Resources/"
# Sign with your own key if you have one, so macOS keeps the Accessibility permission after a
# rebuild. The README says how to make it.
key="Bhop Signing"
if ! security find-certificate -c "$key" >/dev/null 2>&1; then
    echo "No \"$key\" key in Keychain, so macOS asks for Accessibility again after every rebuild."
    key=-
fi
codesign --force --sign "$key" "$new"

rm -rf ../Bhop.app
mv "$new" ../Bhop.app
echo "Built: $(cd .. && pwd)/Bhop.app"
