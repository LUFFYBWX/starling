# Duck Radar

Duck Radar marks suspicious loaded chunk columns using explainable evidence. It must use only block/world data already available to the client; it does not inspect server files, hidden server state, or bypass anti-cheat.

## Refactor status

The scoring core has been changed from fixed trigger points to evidence families with diminishing returns:
- Storage
- Redstone/farm
- Construction
- Lighting
- Furniture

Each observation carries a block kind, family, initial weight and position. Family scores are capped, and repeated evidence contributes less each time. Color classification considers family variety: one family can reach yellow, two families can reach blue, and three families can reach red. A large storage pile alone cannot reach red.

The HUD now displays the contributing family names. New recognized evidence includes concrete, glass, signs, banners, beds, item frames, torches and lanterns. Existing chunk outline rendering, coordinates, loaded-chunk boundary and Trial Chamber metadata exclusion are retained.

## Initial estimated weights

All values below are tuning estimates, not measured probabilities. Precise mode is the default; Sensitive mode increases several evidence weights and reduces the natural-structure penalty.

| Family | Evidence | Precise weight |
|---|---|---:|
| Storage | Chest / trapped chest | 4 |
| Storage | Barrel | 5 |
| Storage | Ender chest | 5 |
| Storage | Shulker box | 12 |
| Redstone/farm | Crafter | 20 |
| Redstone/farm | Observer, comparator, dropper, piston, sticky piston, repeater | 5 |
| Redstone/farm | Dispenser, hopper | 3 |
| Construction | Concrete, glass, stained glass, signs, banners, beds, item frames | 10 |
| Construction | Wool, terracotta, carpet, chain | 2 |
| Lighting | Torch, lantern | 4 |
| Furniture | Workstations and processing blocks | 3 |
| Furniture | Amethyst, spawner and immature geode blocks | 1 |

Default family cap: 35. Default neighborhood contribution: 20% of the strongest adjacent chunk. Default promotion: 3 consecutive scans. Default demotion margin: 8 points. Default red score threshold: 30 when at least three families are present. All are initial estimates and exposed in `RadarSettings`; a settings screen is not yet connected.

## Four-layer target architecture

1. **Collection:** scan block entities and a short key-block list on chunk load/change, keep per-chunk observations and invalidate only changed chunks.
2. **Evidence scoring:** evidence records, family caps, diminishing returns and Precise/Sensitive profiles.
3. **Context:** natural-structure probability, dimension/biome/height hints, optional seed-based placement checks, and 3x3 neighborhood support.
4. **Decision:** 0-100 score, family-diversity color rules and hysteresis.

## Important implementation gaps

This commit is an incremental refactor, not a claim that all four layers are fully integrated:
- The current renderer uses the chunk palette's `blocks_where` index to find a short list of block states in resident, lit chunks, then caches results for two seconds. It does not yet enumerate block entities first or invalidate only the changed chunk on load/update events.
- `RadarTracker` is now stored by the game and applied to live assessments. Promotion requires the configured number of consecutive scans; demotion uses the configured margin.
- 3x3 neighbor support and family union are now wired into the live loaded-observation pipeline.
- The core now exposes an estimated dimension/biome/Y natural-context heuristic and seed setting, but the live renderer does not yet feed biome/dimension/height context or use seed-based structure placement. Known structure metadata continues to exclude the currently listed structures. A seed alone is not enough unless the matching Minecraft version's structure-placement rules are implemented.
- We have not validated false positives against actual in-game villages, mineshafts, bases or farms. The new code must pass CI and then be tested in Minecraft before treating the APK as ready.

## Expected test scenarios

| Scenario | Expected color | Reason |
|---|---|---|
| Village with normal generated houses/workstations | None or yellow | Natural metadata should exclude it; without metadata, natural-context penalty must reduce it |
| Abandoned mineshaft | None or yellow | Structure metadata/context should suppress generated rails, chests and lighting |
| Small player base with storage plus construction | Blue | Two distinct families |
| Large base split across adjacent chunks with storage, construction and redstone | Red on central/neighbor chunks | Three families plus 3x3 support |
| Isolated farm with redstone machinery only | Yellow | One evidence family; redstone alone is not enough for red |

These are acceptance expectations, not observed results yet. The village/mineshaft outcomes depend on receiving reliable structure metadata or a useful context estimate.

## Calibration with real chunks

1. Collect labelled examples: confirmed player bases, farms, villages, mineshafts, strongholds, ancient cities, bastions, geodes and empty terrain.
2. Save only locally observed evidence summaries per chunk: block counts by kind/family, biome/dimension/Y context, structure metadata and final human label.
3. Split examples into tuning and holdout sets. Do not tune and evaluate on the same chunks.
4. Raise weights only when an evidence type separates bases from natural structures; lower weights when it frequently appears in villages/mineshafts.
5. Tune family caps and diminishing-return factor against large storage-only false positives.
6. Measure precision and recall separately for Precise and Sensitive modes. Prefer Precise for fewer false positives.
7. Re-run the five scenario tests after every weight or threshold change.

## Data boundary

Only already-loaded client chunks and visible/client-known block states may be analyzed. The radar must not request hidden server data, read server files/databases, exploit protocol flaws, or evade server protections. Multiplayer use must follow the server's rules.
