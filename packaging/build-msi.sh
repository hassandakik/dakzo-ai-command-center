#!/bin/sh
# Builds the MSI from an already built Windows program, on Linux with wixl.
#   packaging/build-msi.sh <folder with dakzo-foundation.exe and WebView2Loader.dll> <output.msi> [version]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd); from=$(cd "$1" && pwd); out=$2
version=${3:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/src-tauri/Cargo.toml" | head -1)}
files=$(mktemp -d); trap 'rm -rf "$files"' EXIT
cp "$from/dakzo-foundation.exe" "$from/WebView2Loader.dll" "$here/docs/THIRD-PARTY-NOTICES.txt" "$files/"
wixl -a x64 -D Version="$version" -D Files="$files" -D Icon="$here/src-tauri/icons/icon.ico" -o "$out" "$here/packaging/dakzo.wxs"
printf 'Condition\tDescription\r\ns255\tL255\r\nLaunchCondition\tCondition\r\nInstalled OR WEBVIEW2\tDAKZO needs the Microsoft Edge WebView2 Runtime. Install it from Microsoft first, then start this installer again.\r\n' > "$files/LaunchCondition.idt"
msibuild "$out" -i "$files/LaunchCondition.idt"
for sequence in InstallExecuteSequence InstallUISequence; do
  msibuild "$out" -q "INSERT INTO $sequence (Action, Sequence) VALUES ('LaunchConditions', 100)"
done
echo "$out $version"
