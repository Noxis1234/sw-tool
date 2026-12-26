# Dungeon data

One file per dungeon, read from screenshots of Cairos Dungeon (the period is given in the file).

Fields: `dungeon`, `runs`, `zeitraum` (period), `waves[]` with `wave`, `level`, `monsters[]`
(`name`, `boss`, `element`, `hp`, `atk`, `def`, `spd`, `res`, `acc`, `cr`, `cdmg_red`; percentages as numbers).
`name_raw` = original name (Korean), `hinweis` = remarks.

Groups in the app (from the file name): `hall-of-*` = Halls B10, `dimension-*` = Dimension Hole level 5, the rest = Cairos dungeons (Abyss Hard).

Adding a file and building is enough, the app lists it automatically.
