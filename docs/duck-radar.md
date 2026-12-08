# Duck Radar

Duck Radar is the unified exploration overlay for the Duck Client fork.

## Current implementation status

The first in-world integration is committed, but it has not yet been compiled or validated in Minecraft. Independently of the F3 debug overlay, it scans client-loaded, lit chunks in round-robin batches of up to four. Results are cached for 250 ms and suspicious chunk columns are drawn with blue, yellow or red outlines.

The current scan recognizes storage blocks, furnaces, automation blocks, spawners, beds, glass and amethyst clusters. Only storage and redstone/farm are scoring families. Planks are retained only as context for village and abandoned-mineshaft exclusions. Construction materials and SkyBuild are not detection signals. Occupied inventories add at most two points and are ignored when a natural structure is known or a village-like pattern is inferred. The client scans all loaded chunks in round-robin batches of four every 250 ms; per-chunk fingerprints skip reclassification when relevant observations are unchanged. Only the client-visible block states and block entities are read. Single-player can use local chunk structure references when present; on multiplayer servers those references may be absent, so the client falls back to local block-pattern heuristics and cannot query hidden server structure metadata. Trial Chambers are recognized by a low-Y trial spawner together with a vault, at least eight tuff-brick-family blocks, or at least two copper bulbs. A crafter is never part of the Trial Chambers signature.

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

The scoring core uses exactly two families for color: storage and redstone/farm. Functional/work-area blocks, amethyst and spawners are score-only support. Planks are not scored and are retained only as context for natural-structure exclusions. Crafter contributes 10 points. Occupied inventories contribute at most two bonus points and are ignored in known natural structures.

Color promotion is variety-first: one family can produce yellow; two independent families produce blue when a strong trigger is present or the score reaches 28. Strong triggers are a crafter or a shulker associated with storage. Construction materials and SkyBuild do not contribute to scoring, family counts or color promotion. The score remains a heuristic, not a probability. Village-like patterns are evaluated across a 3x3 chunk neighborhood using beds, glass, work-area blocks, planks and storage. Local abandoned-mineshaft patterns (rails, cobwebs, oak fences/planks and low Y) and jungle-temple patterns (mossy/chiseled stone, tripwire, dispensers and pistons together) reduce suspicion scores.

Trial Chambers are identified heuristically from a low-Y trial spawner together with a vault, at least eight tuff-brick-family blocks, or at least two copper bulbs. This signature never uses a crafter. The grouped pattern reduces the score to 35% instead of erasing all player evidence. Known structure metadata also reduces suspicion; on servers where the client does not receive structure references, local block-pattern heuristics are the only available fallback.

## Known gaps after this revision

- Block-entity evidence currently covers occupied chest and furnace inventories only; it does not parse every block-entity type or infer item-value patterns.
- Neighbor chunks contribute only a small score bonus; their family identities are never borrowed to promote a chunk's color. Loaded chunks are scanned four at a time and unchanged observations are skipped using per-chunk fingerprints.
- The Trial Chambers Y band and evidence weights are fixed code defaults. No user-editable scoring settings are planned. Detection changes are appended to `duck-radar.csv` in the game's current working directory with chunk coordinates, color, strong families, evidence reasons, Y range and dimension. On Android this is an app-private file; a user-facing share/export action is not yet implemented.
- Three-scan promotion and one-scan grace demotion hysteresis are implemented for two-family candidates with a strong trigger. Other color transitions are score-driven.
- Automated unit-test fixtures cover village-like layouts, natural mineshaft and jungle-temple patterns, storage/redstone family scoring, natural-structure exclusions, and chunk-border evidence, but they are not real in-game tests. No Android build or runtime validation is claimed until the current branch compiles and the APK is tested on-device.
- Trial Chambers heuristics depend on block states and Y coordinates actually present in client-loaded chunks. Structure references may be missing or incomplete on multiplayer servers; no hidden server metadata is queried.


## Scenario validation fixtures

The core includes automated scenario fixtures for a village-like layout, an abandoned mineshaft with a spawner and loot chest, a grouped Trial Chambers pattern, a small storage/automation base, a large base split across adjacent chunks. These fixtures specify expected classifications in unit tests; they do not replace in-game checks on a real world or server. The latest changes still require CI and Android validation.
