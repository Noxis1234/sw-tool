#!/bin/sh
# Builds the Windows version (x64) on Linux. Run in the repository folder: sh build/make-windows.sh
# Needs: node/npm, python3, curl, Rust with "rustup target add x86_64-pc-windows-gnu" and the package gcc-mingw-w64-x86-64-win32.
# Result: SW-Run-Planer-<version>-windows.zip in the repository folder (extract, start SW-Run-Planer.exe).
set -e
R=$(cd "$(dirname "$0")/.." && pwd)
V=$(cat "$R/VERSION")
W=${TMPDIR:-/tmp}/swrp-windows
rm -rf "$W"; mkdir -p "$W/n"; cd "$W"
python3 "$R/build/build.py"
(cd n && npm init -y >/dev/null && npm install resedit@2 --no-audit --no-fund --ignore-scripts >/dev/null)
E=${ELECTRON:-$(npm view electron version)}
B=https://github.com/electron/electron/releases/download/v$E
curl -fsSL -o e.zip "$B/electron-v$E-win32-x64.zip"
curl -fsSL "$B/SHASUMS256.txt" | grep "electron-v$E-win32-x64.zip" | sed 's/\*.*/ e.zip/' | sha256sum -c -
A="$W/SW-Run-Planer"
python3 -c "import zipfile,sys; zipfile.ZipFile('e.zip').extractall(sys.argv[1])" "$A"
rm -f "$A/resources/default_app.asar"; mkdir -p "$A/resources/app"
mv "$A/electron.exe" "$A/SW-Run-Planer.exe"
node "$R/build/exe_symbol.js" "$W/n/node_modules/resedit" "$A/SW-Run-Planer.exe" "$R/app/icon.png" "$V"
(cd "$R/rust/swopt" && CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc cargo build --release --features gpu --bin swopt_helper --target x86_64-pc-windows-gnu)
cp "$R/rust/swopt/target/x86_64-pc-windows-gnu/release/swopt_helper.exe" "$A/resources/swopt-helper.exe"
cp "$R/app/main.js" "$R/app/preload.js" "$R/app/icon.png" "$R/dist/SW-Run-Planer.html" "$A/resources/app/"
sed "s/\"0.2.0\"/\"$V\"/" "$R/app/package.json" > "$A/resources/app/package.json"
cp "$R/LICENSE.md" "$R/NOTICE.md" "$R/THIRD-PARTY-LICENSES.md" "$A/"
rm -f "$R/SW-Run-Planer-$V-windows.zip"
python3 -c "import shutil,sys; shutil.make_archive(sys.argv[1], 'zip', sys.argv[2], 'SW-Run-Planer')" "$R/SW-Run-Planer-$V-windows" "$W"
echo "done: $R/SW-Run-Planer-$V-windows.zip"
