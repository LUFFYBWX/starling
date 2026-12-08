# Duck Radar

Duck Radar is the unified exploration overlay for the Duck Client fork.

## Current implementation status

The first in-world integration is committed, but it has not yet been compiled or validated in Minecraft. Independently of the F3 debug overlay, it scans up to a 5x5 area of already-loaded chunks around the local player, within 48 blocks above and below the player's Y level. Results are cached for two seconds and suspicious chunk columns are drawn with blue, yellow or red outlines.

The current scan recognizes storage blocks, furnaces, automation blocks, spawners and amethyst clusters. Duck Radar scoring is focused on stashes and player-built activity: dense storage can raise suspicion on its own, while a lone ordinary chest or lone geode cannot. Spawners are excluded from the Duck Radar score and are reserved for a separate optional Spawner Scanner. Activity and tunnel signals are optional corroboration and cannot promote a single ordinary block. Only the exact `minecraft:amethyst_cluster` block is counted, which is the fully grown cluster; small, medium and large buds are not counted. Amethyst remains a supporting clue, not proof of a player-built base. Known natural-structure metadata reduces suspicion, while Trial Chambers also use a grouped low-Y block-pattern heuristic.

Implemented since the initial prototype: spawners no longer affect Duck Radar suspicion scores, and a compact top-right HUD list shows the nearest suspicious loaded chunks with chunk coordinates, distance and score. Still pending: an in-client master toggle and settings, independent block-entity/amethyst ESP with a user toggle, a separate optional Spawner Scanner, detailed reason labels, independent amethyst ESP rendering, broader cache invalidation, compilation of the latest changes, and real Android/in-game validation. Do not treat this commit as a tested APK or a finished release.

## Goals
- One central radar, not a collection of separately enabled modules.
- Mark suspicious chunk boundaries in-world.
- Show independently toggleable ESP for block entities and fully grown amethyst clusters; this is visual-only and does not affect scoring.
- Combine visible, client-known observations into a transparent suspicion score.
- Keep the overlay lightweight on Android.
- Explicitly exclude Trial Chambers from suspicious-structure marking.

## Data boundary
The radar may analyze only world and block data already legitimately available to the running client, such as loaded chunks and visible block states. It must not obtain hidden server data, inspect server files or databases, exploit protocol flaws, bypass server protections, or evade anti-cheat. Multiplayer use must follow the server's rules. The feature should also work in single-player and on servers that permit client-side overlays.

## Unified pipeline
1. Observation: collect block states and positions from the currently loaded client world.
2. Classification: classify supported blocks (containers, furnaces, hoppers, spawners and other explicitly selected types).
3. Structure exclusion: identify known natural structures when that information is available. Trial Chambers are an unconditional exclusion from suspicious-chunk scoring and structure markers.
4. Chunk aggregation: aggregate observations by chunk coordinates (`x >> 4`, `z >> 4`).
5. Scoring: calculate an explainable score from configurable evidence, not from a single block.
6. Rendering: draw chunk boundary outlines and block ESP using the existing render extension points.
7. UI: expose one Duck Radar entry with a master toggle, range/performance settings, block categories, and a small legend.

## Initial block categories
- Storage: chest, trapped chest, barrel, ender chest, shulker boxes.
- Processing: furnace, smoker, blast furnace.
- Transport and automation: hopper, dispenser, dropper, crafter.
- Other: spawner and additional user-selected block types.
Block ESP must use distinct, readable colors and must not allocate or rebuild large lists every frame.

## Suspicious chunk boundaries
- Draw a clear outline around each chunk that crosses the configured suspicion threshold.
- Use a second visual state for a high-confidence chunk.
- Provide a nearby coordinate label or list entry with chunk X/Z and the evidence contributing to its score.
- Recompute only when relevant loaded chunk data changes, not every rendered frame.
- Do not mark chunks solely because they contain a naturally generated structure.
- Trial Chambers and their contents must never contribute to suspicion scores or receive suspicious-structure markers.

## Scoring principles
The score must be explainable. Each contributing observation should have a named reason and weight. A lone ordinary chest or furnace should not automatically label a chunk as a base. Multiple distinct storage/automation observations may raise a chunk's score. Natural-structure evidence is reduced before final color classification; grouped Trial Chambers patterns receive a separate penalty.

## Android performance requirements
- Bound work to loaded chunks and a configurable scan radius.
- Avoid full-world scans and per-frame block rescans.
- Cache per-chunk results and invalidate only changed chunks.
- Keep rendering batched and avoid per-block draw calls where possible.
- Provide a low-cost mode for devices with limited memory or GPU headroom.

## Delivery phases
1. Integration audit: complete. The existing game debug-gizmo path and loaded-world data are used; no new server data path is added.
2. Chunk scan and overlay prototype: initial integration committed. It scans a bounded area and draws scored chunk-column outlines.
3. Block ESP: pending.
4. Chunk scoring: initial scoring and activity gates are connected; reason labels and tuning are pending.
5. Structure exclusions: metadata-based exclusions are connected; in-game false-positive validation is pending.
6. Android validation: pending. No APK build or device test has been completed.

## Acceptance criteria
- One master Duck Radar toggle controls the integrated feature.
- Suspicious chunks are outlined clearly and their X/Z coordinates can be inspected.
- Block ESP categories are rendered consistently.
- Trial Chambers are never marked as suspicious.
- No hidden server data or anti-cheat evasion is used.
- Scanning is incremental and bounded to client-loaded data.
- Tests cover chunk-coordinate mapping, score aggregation, cache invalidation and Trial Chamber exclusion.

## Evidence scoring revision

The current scoring core now separates four families: storage, redstone/automation, construction materials, and functional/work-area blocks. Repeated containers have diminishing returns; common planks are capped and low-weight, while cherry, mangrove and bamboo planks use a one-block rare-material cap. Concrete contributes 12 points and crafter contributes 10 points; neither can turn a one-family chunk blue by itself.

Color promotion is variety-first: yellow can represent one family, blue requires at least two families, and red requires three families. A two-family chunk with a strong trigger and score of at least 25 is promoted to red only after two consecutive cache refreshes (the refresh interval is two seconds). The score remains a confidence heuristic, not a probability.

Trial Chambers are no longer an unconditional whole-chunk exclusion in the scoring core. A grouped low-Y pattern (trial spawner plus vault, a tuff-brick cluster, or multiple copper bulbs) reduces the score to 35% instead of erasing all player evidence. Structure metadata for other known generated structures reduces score to 55%. A crafter is not used as a Trial Chambers marker.

## Known gaps after this revision

- Block-entity evidence currently covers occupied chest and furnace inventories only; it does not parse every block-entity type or infer item-value patterns.
- Sky-build detection uses WORLD_SURFACE plus a whitelist of natural blocks and recognizable player-style materials. It is a heuristic, not the server's original terrain heightmap, and can miss builds under natural canopy or flag naturally generated structures when structure references are unavailable.
- Neighbor evidence is a low-weight 3x3 family union; it does not merge full neighboring scores. The 5x5 scan is still rebuilt every two seconds rather than invalidated per changed chunk.
- The Trial Chambers Y band and evidence weights are currently code defaults, not yet exposed as user-editable settings. Per-dimension ranges, precise/sensitive modes, seed tuning, JSON/CSV export and editable block lists remain pending.
- Two-scan promotion and two-scan demotion hysteresis are implemented for the strongest red candidate. Other color transitions are still score-driven.
- The six named scenarios have been added as automated unit-test fixtures, but they are not real in-game tests. No Android build or runtime validation is claimed until the current branch compiles and the APK is tested on-device.
- Trial Chambers heuristics depend on block states and Y coordinates actually present in client-loaded chunks. Structure references may be missing or incomplete on multiplayer servers; no hidden server metadata is queried.


## Scenario validation fixtures

The core now includes six automated scenario fixtures: a metadata-tagged village, an abandoned mineshaft with a spawner and loot chest, a grouped Trial Chambers pattern, a small storage/automation/concrete base, a large base split across adjacent chunks, and a single sky-build signal. These fixtures specify expected classifications in unit tests; they do not replace in-game checks on a real world or server.
