# Open sharing format (version 3)

Under *Options › Share* you can pass on and import ratings, tier lists, teams and decks. The format is open: anyone can write such texts by hand or with their own tool.

- It is plain JSON text. Paste it directly, or packed as `SWRP3:` + Base64 (UTF-8) of the same JSON.
- **All sections are optional.** Missing sections and fields stay as they are for the receiver. Each part can be deselected when importing.
- **Unknown sections do no harm:** they are shown and skipped, so new sections can be added without breaking older versions.
- **Data only, no program code.** There is a trial run before importing; if something does not fit, nothing is changed.

The section names are German and are the same in both languages.

| Section | Content | On import |
|---|---|---|
| `von` (from), `notiz` (note) | free text, shown to the receiver | – |
| `runen` (runes) | `tier`, `sets`, `wish`, `wishMain`, `wmPct`, `combos`, `weak`, `bund`, `start`, `flat`, `flatX`, `xtier`, `xs` | replaced |
| `artefakte` (artifacts) | `tier`, `props`, `mains`, `combos`, `resc`, `cres` | replaced |
| `relikte` (relics) | `grid`, `lv` | replaced |
| `steine` (grindstones and gems) | `keep`, `rule`, `rules`, `of`, `tbl` | replaced |
| `optimizer` | `pool`, `lvl`, `rv`, `exSets`, `noBroken`, `onlyEq`, `withAR`, `intang`, `elAdv`, `maxBuilds` | replaced |
| `tierlisten` (tier lists) | list of `{ name, stufen: [{ name, farbe: "#rrggbb", monster: [...] }] }` (`stufen` = tiers, `farbe` = color) | added |
| `teams` | list of `{ name, monster: [{ id or name, min: { SPD: 200 }, max, effMin: { "E-DMG": 1 }, effMax }] }` | added |
| `decks` | list of `{ name, monster: [...] }` | added |

Monsters are given by game number (`id`) or English name (`"Lushen"`). Stats are called HP, ATK, DEF, SPD, CR, CD, RES, ACC. Set and stat numbers are those of the game.

To add a new section, extend the list `G` or `KNOWN` in `esVals()` (Main.dc.html). Old codes `SWRP1:`/`SWRP2:` can still be read.
