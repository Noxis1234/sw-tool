# Exporter plugin: SW-Tool

Optional add-on for the [Summoners War Exporter](https://github.com/Xzandro/sw-exporter). With it, new items show up in the SW Run-Planer while you play.

The exporter's own *LiveSync* plugin does not recognize the current Dimension Hole results and some rune upgrades. This plugin adds:

- runes and artifacts dropped in the Dimension Hole
- rune upgrades, single or many at once
- summons: which scroll, how many and which monsters. The Summoning Tracker then counts by itself

You do not need it to import your account. Live updates work in the desktop app only, not in the browser version.

## Installation

1. Download [`SW-Tool.js`](SW-Tool.js) (open the file, then use the download button).
2. In the exporter settings, look up your **Files Path**. Put the file into the `plugins` folder inside it. By default that is `Summoners War Exporter Files/plugins` on your desktop.
   If you still have the older `DimensionHoleLive.js` there, delete it. It is replaced by this file.
3. Restart the exporter. **SW-Tool** now appears in the plugin settings.
4. Enable **LiveSync** there as well. Dimension Hole drops and rune upgrades are only reported while LiveSync is enabled. Summons work without it.
5. In the SW Run-Planer, open *Options* and choose the exporter's JSON file or folder. New items then appear on the start page.

## Troubleshooting

- **The plugin list in the exporter is empty:** a file in the `plugins` folder is damaged. Remove it, restart the exporter and download it again. The file must end in `.js`, not `.js.txt` or `.html`.
- **Nothing arrives:** check that the proxy is running, LiveSync is enabled, and a `live` folder with new files appears in your Files Path.

## What it does with your data

The plugin only writes small files to the `live` folder on your computer. It sends nothing over the internet. The files contain your account ID, so do not share them.
