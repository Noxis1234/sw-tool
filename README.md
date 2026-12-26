# SW Run-Planer

Free, unofficial helper for **Summoners War: Sky Arena**. Runs on your own computer, in English and German.

![Optimizer](images/optimizer.png)

- **Optimizer:** find runes, artifacts and relics for one monster or a whole team, by damage, survival or rune efficiency
- **Damage check** against dungeon waves and bosses
- **Speed/Ticks:** turn order and speed tuning
- **Runes:** rate and compare runes, artifacts, relics, grindstones and gems
- **Decks, tier lists, dungeons, summoning tracker**, effects and calculators

## Getting started

Downloads for Linux and Windows are under [Releases](https://github.com/Noxis1234/sw-run-planer-app/releases).

- **Linux:** download the `.AppImage`, make it executable, start it.
- **Windows:** download the `.zip`, extract it, start `SW-Run-Planer.exe`. The Windows version is new and has not been tested much yet. The program is not signed, so Windows may show a warning.
- **Browser:** download `dist/SW-Run-Planer.html` and open it. The faster search core, automatic import and data updates are only available in the app.

To load your account you need the JSON file from the [Summoners War Exporter](https://github.com/Xzandro/sw-exporter). Import it under *Options*.

Optional: the [exporter plugin](exporter-plugin/README.md) shows Dimension Hole drops and rune upgrades live while you play.

Playing the **Steam version on Linux**? See the [guide for the exporter on Linux](exporter-linux/README.md).

You can switch the language under *Options → Sprache / Language*.

## Your data

Everything stays on your computer. The app only goes online when you press *Update data (SWARFARM)*.

**Never share your export file:** it contains account IDs and session data.

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md): you may use, change and share the program, but not for commercial purposes.

Game names and images belong to Com2uS and are not covered, see [NOTICE.md](NOTICE.md). Libraries: [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

## Building

`Main.dc.html` is the source of the app, `dist/` is generated. The code comments and some file names are in German.

```bash
python3 build/build.py          # dist/SW-Run-Planer.html
sh build/make-appimage.sh       # Linux
sh build/make-windows.sh        # Windows (built on Linux)
```

- Search core: `rust/swopt`. For WebAssembly, run `cargo build --release --target wasm32-unknown-unknown` there and copy `swopt.wasm` to `build/`.
- Translations: `daten/sprache/en.json` (German → English), check them with `node build/sprache_pruefen.js`.
- Dungeon data: [daten/README.md](daten/README.md)
- Format for sharing ratings, tier lists, teams and decks: [docs/SHARING-FORMAT.md](docs/SHARING-FORMAT.md)
