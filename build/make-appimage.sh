#!/bin/sh
# Builds an AppImage (Linux x86_64). Run in the repository folder: sh build/make-appimage.sh
# Needs: node/npm, python3 and internet (downloads Electron from npm and appimagetool from GitHub). Rust is optional (faster search core).
# Result: SW-Tool-<version>-x86_64.AppImage in the repository folder.
set -e
R=$(cd "$(dirname "$0")/.." && pwd)
V=$(cat "$R/VERSION")
W=${TMPDIR:-/tmp}/swrp-appimage
rm -rf "$W"; mkdir -p "$W"; cd "$W"
python3 "$R/build/build.py"
mkdir el && cd el && npm init -y >/dev/null && npm install electron --save-dev --no-audit --no-fund >/dev/null && cd ..
# if npm skipped the install script (ignore-scripts): fetch Electron directly
[ -d el/node_modules/electron/dist ] || node el/node_modules/electron/install.js
A="$W/SW-Tool.AppDir"
mkdir -p "$A/usr/app/resources/app"
cp -r el/node_modules/electron/dist/. "$A/usr/app/"
rm -f "$A/usr/app/resources/default_app.asar"
# Fast search core (Rust) as a helper next to the app; without Rust the built-in WebAssembly core is used
if (cd "$R/rust/swopt" && cargo build --release --features gpu --bin swopt_helper >/dev/null 2>&1); then cp "$R/rust/swopt/target/release/swopt_helper" "$A/usr/app/resources/swopt-helper"; else echo "Note: Rust is missing, the fast search core is not included"; fi
cp "$R/app/main.js" "$R/app/preload.js" "$R/app/icon.png" "$R/dist/SW-Tool.html" "$A/usr/app/resources/app/"
sed "s/\"0.2.0\"/\"$V\"/" "$R/app/package.json" > "$A/usr/app/resources/app/package.json"
cp "$R/LICENSE.md" "$R/NOTICE.md" "$R/THIRD-PARTY-LICENSES.md" "$A/usr/app/resources/app/"
cp "$R/app/icon.png" "$A/sw-tool.png"
cat > "$A/sw-tool.desktop" <<D
[Desktop Entry]
Type=Application
Name=SW-Tool
Exec=AppRun
Icon=sw-tool
Categories=Utility;Game;
Terminal=false
D
cat > "$A/AppRun" <<'D'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
exec "$HERE/usr/app/electron" --no-sandbox "$@"
D
chmod +x "$A/AppRun"
curl -L -o appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x appimagetool
ARCH=x86_64 ./appimagetool --appimage-extract-and-run "$A" "$R/SW-Tool-$V-x86_64.AppImage"
echo "done: $R/SW-Tool-$V-x86_64.AppImage"
