# Duck Radar

Duck Radar is the unified exploration overlay for the Duck Client fork.

## Current implementation status

The first in-world integration is committed, but it has not yet been compiled or validated in Minecraft. Independently of the F3 debug overlay, it scans client-loaded, lit chunks in round-robin batches of up to four. Results are cached for 250 ms and suspicious chunk columns are drawn with blue, yellow or red outlines.

The current scan recognizes storage, work-area, automation and natural-structure evidence in loaded chunks. Detection is spatial and conservative: at least four storage blocks must form a local cluster within eight blocks before storage can produce a mark. Isolated chests, barrel pairs, single crafters and isolated redstone components are weak clues only. Redstone corroborates a storage area only when several different components form a nearby cluster. Known natural structures, grouped Trial Chambers, abandoned mineshafts, jungle temples and strong village-like settlement layouts are excluded rather than merely receiving a small score penalty. No construction-material or SkyBuild signal is used.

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
The score must be explainable. Each contributing observation should have a named reason and weight. A lone ordinary chest or furnace should not automatically label a chunk as a base. Multiple distinct storage/automation observations may raise a chunk's score. Known natural-structure signatures are hard exclusions, not score discounts. Weak evidence is not promoted merely because unrelated blocks happen to share a chunk.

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

The scoring core does not use families. It scores local storage density, connected hoppers, nearby shulkers, occupied inventories and multi-type redstone only when the machinery is spatially connected to storage. Yellow begins at 12 points with a real storage cluster. Blue requires at least 24 points plus corroboration close to the storage cluster, or an exceptionally dense cluster with occupied inventories. A red mark is stricter: at least eight clustered storage blocks plus a nearby hopper, shulker, multi-type redstone group or multiple occupied containers, confirmed in three separate scans. Storage and redstone elsewhere in the same chunk do not count as corroboration. Adjacent chunks never lend evidence identities; they add only a small bonus when each independently has a storage candidate. Trial Chambers signatures are also checked across a 3x3 chunk neighborhood so a structure split by a chunk border is not mistaken for a base. Village-like layouts are excluded only with a broad balanced signature. Local abandoned-mineshaft and jungle-temple signatures are excluded.

Trial Chambers are identified heuristically from a low-Y trial spawner together with a vault, at least eight tuff-brick-family blocks, or at least two copper bulbs. This signature never uses a crafter. The grouped Trial Chambers signature, including signatures split across adjacent chunks, is an exclusion and produces no base mark. Known structure metadata is also treated as a hard exclusion; on servers where the client does not receive structure references, local block-pattern heuristics are the only available fallback.

## Known gaps after this revision

- Block-entity evidence currently covers occupied chest and furnace inventories only; it does not parse every block-entity type or infer item-value patterns.
- Neighbor chunks contribute only a small score bonus; their evidence is never borrowed to promote a chunk's color. Loaded chunks are scanned four at a time and unchanged observations are skipped using per-chunk fingerprints.
- The Trial Chambers Y band and evidence weights are fixed code defaults. No user-editable scoring settings are planned. Detection changes are appended to `duck-radar.csv` in the game's current working directory with chunk coordinates, color, high-confidence flag, evidence reasons, Y range and dimension. On Android this is an app-private file; a user-facing share/export action is not yet implemented.
- Three-scan promotion and one-scan grace demotion hysteresis are implemented for high-confidence candidates with corroborating evidence. Redstone clusters distant from storage cannot raise the score or confidence of that storage candidate. Other color transitions are score-driven.
- Automated unit-test fixtures cover village-like layouts, natural mineshaft and jungle-temple patterns, spatial storage and redstone clustering, natural-structure exclusions, and chunk-border evidence, but they are not real in-game tests. No Android build or runtime validation is claimed until the current branch compiles and the APK is tested on-device.
- Trial Chambers heuristics depend on block states and Y coordinates actually present in client-loaded chunks. Structure references may be missing or incomplete on multiplayer servers; no hidden server metadata is queried.


## Scenario validation fixtures

The core includes automated scenario fixtures for a village-like layout, an abandoned mineshaft with a spawner and loot chest, a grouped Trial Chambers pattern, storage with nearby multi-type redstone and isolated redstone away from storage, a large base split across adjacent chunks. These fixtures specify expected classifications in unit tests; they do not replace in-game checks on a real world or server. The latest changes still require CI and Android validation.
