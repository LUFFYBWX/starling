//! Duck Radar classification core.
//!
//! Base and farm evidence are classified separately, then exposed as one chunk
//! assessment. Only observations from already-loaded client chunks may be fed here.
use std::collections::{BTreeMap, BTreeSet};

/// Block families relevant to the integrated Base/Farm radar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvidenceKind {
    Chest,
    TrappedChest,
    Barrel,
    EnderChest,
    ShulkerBox,
    Furnace,
    Smoker,
    BlastFurnace,
    Hopper,
    Dispenser,
    Dropper,
    Crafter,
    Spawner,
    /// Fully grown amethyst cluster.
    AmethystCluster,
    /// Immature geode crystals. Any one suppresses the geode support signal
    /// for this chunk until geodes can be identified individually.
    AmethystSmallBud,
    AmethystMediumBud,
    AmethystLargeBud,
    /// Used by the world adapter when it can identify budding-amethyst blocks.
    BuddingAmethyst,
    CraftingTable,
    EnchantingTable,
    Anvil,
    BrewingStand,
    Stonecutter,
    Workstation,
    Piston,
    StickyPiston,
    Observer,
    Repeater,
    Comparator,
    RedstoneTorch,
    /// Kept for compatibility with older adapters; never scores by itself.
    ConstructionBlock,
    Concrete,
    CommonPlanks,
    RarePlanks,
    TrialSpawner,
    Vault,
    TuffBricks,
    CopperBulb,
    /// Player-style evidence found above the highest natural block in a column.
    SkyBuild,
    /// A container block entity with at least one occupied inventory slot.
    FilledContainer,
    /// Bed blocks help identify naturally generated village layouts.
    Bed,
    /// Glass blocks help identify naturally generated village layouts.
    Glass,
    /// Medium-strength materials found above natural terrain.
    SkyBuildSupport,
    Terracotta,
    Rail,
    Cobweb,
    OakFence,
    MossyStone,
    ChiseledStoneBricks,
    Tripwire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockObservation {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: EvidenceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectionMode { Sensitive, Precise }

pub const BLUE_SCORE_THRESHOLD: u8 = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspicionLevel {
    None,
    Blue,
    Yellow,
    Red,
}

impl SuspicionLevel {
    pub fn from_score(score: u8) -> Self {
        match score {
            25..=100 => Self::Red,
            15..=24 => Self::Blue,
            10..=14 => Self::Yellow,
            _ => Self::None,
        }
    }

    /// ARGB colours: yellow = initial, blue = strong, red = very strong.
    pub fn argb(self) -> Option<u32> {
        match self {
            Self::None => None,
            Self::Yellow => Some(0xFFFF_D21F),
            Self::Blue => Some(0xFF20_80FF),
            Self::Red => Some(0xFFFF_3030),
        }
    }
}

/// Retained for adapters that already collect these signals. Tunnels and player
/// proximity deliberately do not create a base/farm detection on their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivitySignals {
    pub observed_block_changes: u16,
    pub player_nearby: bool,
    pub tunnel_pattern: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkAssessment {
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// Highest confidence score of the two independent classifications.
    pub score: u8,
    pub level: SuspicionLevel,
    pub observations: usize,
    pub base_detected: bool,
    pub farm_detected: bool,
    pub base_score: u8,
    pub farm_score: u8,
    /// Number of independent evidence families represented in this chunk.
    pub family_count: u8,
    /// Bitset of storage, automation, construction and work-area families.
    pub family_mask: u8,
    /// A high-specificity trigger such as a crafter or concrete cluster.
    pub strong_trigger: bool,
    pub reasons: Vec<&'static str>,
}

impl ChunkAssessment {
    fn excluded(chunk_x: i32, chunk_z: i32) -> Self {
        Self {
            chunk_x,
            chunk_z,
            score: 0,
            level: SuspicionLevel::None,
            observations: 0,
            base_detected: false,
            farm_detected: false,
            base_score: 0,
            farm_score: 0,
            family_count: 0,
            family_mask: 0,
            strong_trigger: false,
            reasons: vec!["natural structure exclusion"],
        }
    }
}

fn count(counts: &BTreeMap<EvidenceKind, usize>, kind: EvidenceKind) -> usize {
    counts.get(&kind).copied().unwrap_or(0)
}

fn near(a: &BlockObservation, b: &BlockObservation, radius: i64) -> bool {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    let dz = i64::from(a.z) - i64::from(b.z);
    dx * dx + dy * dy + dz * dz <= radius * radius
}

fn has_nearby_pair(
    left: &[BlockObservation],
    right: &[BlockObservation],
    radius: i64,
) -> bool {
    left.iter().any(|a| right.iter().any(|b| near(a, b, radius)))
}

fn has_close_pair(blocks: &[BlockObservation], radius: i64) -> bool {
    (0..blocks.len()).any(|i| {
        ((i + 1)..blocks.len()).any(|j| near(&blocks[i], &blocks[j], radius))
    })
}

/// Evaluate one chunk. More than five chests, a nearby barrel pair, or a
/// shulker beside storage can independently trigger the Base classification.
/// High-specificity redstone components can independently trigger Farm;
/// hoppers and redstone torches are supporting evidence only.
pub fn assess_chunk(
    chunk_x: i32,
    chunk_z: i32,
    observations: &[BlockObservation],
    activity: ActivitySignals,
    in_natural_structure: bool,
) -> ChunkAssessment {
    assess_chunk_with_mode(chunk_x, chunk_z, observations, activity, in_natural_structure, DetectionMode::Sensitive)
}

pub fn assess_chunk_with_mode(
    chunk_x: i32,
    chunk_z: i32,
    observations: &[BlockObservation],
    _activity: ActivitySignals,
    in_natural_structure: bool,
    mode: DetectionMode,
) -> ChunkAssessment {
    let mut unique = BTreeMap::new();
    for block in observations {
        if block.x.div_euclid(16) == chunk_x && block.z.div_euclid(16) == chunk_z {
            unique.insert((block.x, block.y, block.z, block.kind), block.kind);
        }
    }
    let blocks: Vec<BlockObservation> = unique
        .iter()
        .map(|(&(x, y, z, _), &kind)| BlockObservation { x, y, z, kind })
        .collect();
    let mut counts = BTreeMap::<EvidenceKind, usize>::new();
    for block in &blocks {
        *counts.entry(block.kind).or_default() += 1;
    }
    let total = blocks.iter().filter(|b| b.kind != EvidenceKind::Spawner).count();
    let mut reasons = Vec::new();

    // Family 1: storage. Repeated containers have diminishing returns.
    let chests = count(&counts, EvidenceKind::Chest) + count(&counts, EvidenceKind::TrappedChest);
    let barrels = count(&counts, EvidenceKind::Barrel);
    let shulkers = count(&counts, EvidenceKind::ShulkerBox);
    let ender = count(&counts, EvidenceKind::EnderChest);
    let storage_count = chests + barrels + shulkers + ender;
    let filled_containers = count(&counts, EvidenceKind::FilledContainer);
    let spawners = count(&counts, EvidenceKind::Spawner);
    let barrel_blocks: Vec<_> = blocks.iter().filter(|b| b.kind == EvidenceKind::Barrel).copied().collect();
    let shulker_blocks: Vec<_> = blocks.iter().filter(|b| b.kind == EvidenceKind::ShulkerBox).copied().collect();
    let storage_blocks: Vec<_> = blocks.iter().filter(|b| matches!(
        b.kind, EvidenceKind::Chest | EvidenceKind::TrappedChest | EvidenceKind::Barrel | EvidenceKind::EnderChest
    )).copied().collect();
    let barrel_cluster = has_close_pair(&barrel_blocks, 6);
    let shulker_with_storage = has_nearby_pair(&shulker_blocks, &storage_blocks, 8);
    let storage_trigger = chests >= 6 || barrel_cluster || shulker_with_storage;
    let mut base_score = 0usize;
    // Occupied inventories are weak corroboration and are ignored when the
    // caller has structure metadata or the local block pattern looks village-like.
    if filled_containers > 0 && !in_natural_structure && !village_like {
        base_score += filled_containers.min(2);
        reasons.push("occupied container inventory bonus");
    }
    if storage_trigger {
        base_score += 16 + chests.saturating_sub(5).min(12) + (if barrel_cluster { 5 } else { 0 }) + (if shulker_with_storage { 8 } else { 0 });
        reasons.push("storage concentration");
    } else if storage_count > 0 {
        base_score += storage_count.min(5) * 2;
        reasons.push("small storage presence");
    }
    let hoppers = count(&counts, EvidenceKind::Hopper);
    if storage_trigger && hoppers > 0 {
        base_score += hoppers.min(4) * 2;
        reasons.push("hoppers supporting storage");
    }

    if spawners > 0 {
        base_score += spawners.min(2);
        reasons.push("spawner supporting evidence");
    }

    // Family 2: redstone and automation. Crafter is deliberately a 10-point
    // high-specificity trigger, not a Trial Chambers marker.
    let crafters = count(&counts, EvidenceKind::Crafter);
    let repeaters = count(&counts, EvidenceKind::Repeater);
    let comparators = count(&counts, EvidenceKind::Comparator);
    let observers = count(&counts, EvidenceKind::Observer);
    let droppers = count(&counts, EvidenceKind::Dropper);
    let pistons = count(&counts, EvidenceKind::Piston) + count(&counts, EvidenceKind::StickyPiston);
    let dispensers = count(&counts, EvidenceKind::Dispenser);
    let redstone_torches = count(&counts, EvidenceKind::RedstoneTorch);
    let strong_components = repeaters + comparators + observers + droppers + pistons;
    let dispenser_trigger = dispensers >= 2 || (dispensers > 0 && strong_components > 0);
    let farm_detected = crafters > 0 || strong_components > 0 || dispenser_trigger;
    let mut farm_score = 0usize;
    if crafters > 0 {
        farm_score += 10;
        reasons.push("crafter automation");
    }
    if strong_components > 0 {
        farm_score += 12 + (strong_components.saturating_sub(1).min(5) * 2);
        reasons.push("redstone machinery");
    }
    if dispenser_trigger {
        farm_score += 8;
        reasons.push("dispenser mechanism group");
    }
    let component_types = [repeaters, comparators, observers, droppers, pistons, dispensers, crafters]
        .into_iter().filter(|n| *n > 0).count();
    if component_types >= 2 {
        farm_score += 5;
        reasons.push("varied redstone components");
    }
    let _supporting_redstone = hoppers + redstone_torches;

    // Family 3: construction. Common planks are deliberately low-weight and
    // capped; rare wood has a one-block trigger but still needs corroboration.
    let concrete = count(&counts, EvidenceKind::Concrete);
    let common_planks = count(&counts, EvidenceKind::CommonPlanks);
    let rare_planks = count(&counts, EvidenceKind::RarePlanks);
    let sky_build = count(&counts, EvidenceKind::SkyBuild);
    let sky_build_support = count(&counts, EvidenceKind::SkyBuildSupport);
    let terracotta = count(&counts, EvidenceKind::Terracotta);
    const SKY_BUILD_SUPPORT_MIN_BLOCKS: usize = 8;
    let strong_sky_build = sky_build > 0 || terracotta > 0;
    let construction_present = concrete > 0 || rare_planks > 0 || terracotta > 0 || strong_sky_build;
    let construction_score = concrete.min(1) * 12
        + terracotta.min(1) * 12
        + rare_planks.min(1) * 4
        + common_planks.min(24)
        + sky_build.min(1) * 12
        + if sky_build_support >= SKY_BUILD_SUPPORT_MIN_BLOCKS { 8 } else { 0 };
    if construction_score > 0 {
        reasons.push("player-style construction materials");
    }
    if sky_build > 0 {
        reasons.push("construction above natural surface");
    }
    let strong_construction = concrete > 0 || terracotta > 0;

    // Family 4: functional/work-area blocks. These corroborate rather than
    // independently identify a base.
    let work_area = count(&counts, EvidenceKind::Furnace)
        + count(&counts, EvidenceKind::Smoker)
        + count(&counts, EvidenceKind::BlastFurnace)
        + count(&counts, EvidenceKind::CraftingTable)
        + count(&counts, EvidenceKind::EnchantingTable)
        + count(&counts, EvidenceKind::Anvil)
        + count(&counts, EvidenceKind::BrewingStand)
        + count(&counts, EvidenceKind::Stonecutter)
        + count(&counts, EvidenceKind::Workstation);
    if work_area >= 2 {
        base_score += 5;
        reasons.push("work-area blocks");
    }
    if storage_trigger && count(&counts, EvidenceKind::AmethystCluster) > 0 {
        let immature = count(&counts, EvidenceKind::AmethystSmallBud)
            + count(&counts, EvidenceKind::AmethystMediumBud)
            + count(&counts, EvidenceKind::AmethystLargeBud);
        if immature == 0 {
            base_score += 5;
            reasons.push("fully grown amethyst supporting evidence");
        }
    }

    // Trial Chambers are recognized from a grouped pattern, never from a
    // crafter. A low-Y trial spawner plus vault/tuff/copper evidence reduces
    // natural-structure suspicion without erasing unrelated player evidence.
    let rails = count(&counts, EvidenceKind::Rail);
    let cobwebs = count(&counts, EvidenceKind::Cobweb);
    let oak_fences = count(&counts, EvidenceKind::OakFence);
    let mossy_stone = count(&counts, EvidenceKind::MossyStone);
    let chiseled_stone = count(&counts, EvidenceKind::ChiseledStoneBricks);
    let tripwire = count(&counts, EvidenceKind::Tripwire);
    let min_y = blocks.iter().map(|b| b.y).min().unwrap_or(320);
    let abandoned_mineshaft_pattern = min_y < 50 && rails >= 6 && cobwebs >= 2
        && (oak_fences > 0 || common_planks >= 8);
    let jungle_temple_pattern = mossy_stone + chiseled_stone >= 6 && tripwire >= 2
        && dispensers > 0 && pistons > 0;
    if abandoned_mineshaft_pattern { reasons.push("abandoned mineshaft pattern: score reduced"); }
    if jungle_temple_pattern { reasons.push("jungle temple pattern: score reduced"); }

    let trial_spawners = count(&counts, EvidenceKind::TrialSpawner);
    let vaults = count(&counts, EvidenceKind::Vault);
    let tuff = count(&counts, EvidenceKind::TuffBricks);
    let bulbs = count(&counts, EvidenceKind::CopperBulb);
    let low_y_trial = blocks.iter().any(|b| b.kind == EvidenceKind::TrialSpawner && (-48..=-10).contains(&b.y));
    let trial_pattern = low_y_trial && (vaults > 0 || tuff >= 8 || bulbs >= 2);
    if trial_pattern {
        reasons.push("Trial Chambers pattern: score reduced");
    }

    let natural_structure_probable = in_natural_structure
        || abandoned_mineshaft_pattern || jungle_temple_pattern;

    // Only the three strong families affect color. Workstations, amethyst,
    // spawners and occupied inventories remain score-only supporting clues.
    let mut family_mask = 0u8;
    if storage_trigger || storage_count >= 3 { family_mask |= 1 << 0; }
    if farm_detected { family_mask |= 1 << 1; }
    if construction_present { family_mask |= 1 << 2; }
    let strong_trigger = crafters > 0 || strong_construction || shulker_with_storage || strong_sky_build;
    let village_override = crafters > 0 || strong_construction || shulker_with_storage;
    if natural_structure_probable && !village_override {
        family_mask = 0;
    }
    let family_count = family_mask.count_ones() as u8;
    let mut score = (base_score + farm_score + construction_score).min(100);
    if trial_pattern { score = score * 35 / 100; }
    if natural_structure_probable && !trial_pattern {
        score = score * 35 / 100;
        reasons.push("natural structure pattern: score reduced");
    }
    let score = score.min(100) as u8;
    let level = if family_count >= 3 && strong_trigger {
        SuspicionLevel::Red
    } else if family_count >= 2 {
        if strong_trigger || (mode == DetectionMode::Sensitive && score >= BLUE_SCORE_THRESHOLD) {
            SuspicionLevel::Blue
        } else {
            SuspicionLevel::Yellow
        }
    } else if family_count == 1 && score >= 8 {
        SuspicionLevel::Yellow
    } else {
        SuspicionLevel::None
    };
    ChunkAssessment {
        chunk_x, chunk_z, score, level, observations: total,
        base_detected: storage_trigger, farm_detected,
        base_score: base_score.min(100) as u8,
        farm_score: farm_score.min(100) as u8,
        family_count, family_mask, strong_trigger, reasons,
    }
}

/// Group loaded-world observations by chunk. The caller supplies chunks that
/// belong to Trial Chambers so generated storage is not mistaken for a base.
fn chunks_for_village(observations: &[BlockObservation]) -> BTreeMap<(i32, i32), Vec<BlockObservation>> {
    let mut chunks = BTreeMap::new();
    for b in observations { chunks.entry((b.x.div_euclid(16), b.z.div_euclid(16))).or_insert_with(Vec::new).push(*b); }
    chunks
}

pub fn assess_loaded_observations(
    observations: &[BlockObservation],
    trial_chambers: &BTreeSet<(i32, i32)>,
) -> Vec<ChunkAssessment> {
    assess_loaded_observations_with_mode(observations, trial_chambers, DetectionMode::Sensitive)
}

pub fn assess_loaded_observations_with_mode(
    observations: &[BlockObservation],
    trial_chambers: &BTreeSet<(i32, i32)>,
    mode: DetectionMode,
) -> Vec<ChunkAssessment> {
    let mut chunks = BTreeMap::<(i32, i32), Vec<BlockObservation>>::new();
    for block in observations {
        let key = (block.x.div_euclid(16), block.z.div_euclid(16));
        chunks.entry(key).or_default().push(*block);
    }
    let mut assessments: Vec<_> = chunks
        .into_iter()
        .map(|((cx, cz), blocks)| {
            assess_chunk_with_mode(
                cx,
                cz,
                &blocks,
                ActivitySignals::default(),
                trial_chambers.contains(&(cx, cz)),
                mode,
            )
        })
        .collect();

    // Evaluate village-like patterns across a 3x3 neighborhood. Functional
    // blocks and ordinary village materials are context, never strong families.
    let mut village_chunks = BTreeSet::new();
    let block_map: BTreeMap<_, Vec<BlockObservation>> = chunks_for_village(observations);
    for &(cx, cz) in block_map.keys() {
        let mut beds = 0usize; let mut glass = 0usize; let mut work = 0usize;
        let mut planks = 0usize; let mut storage = 0usize;
        for dx in -1..=1 { for dz in -1..=1 {
            if let Some(bs) = block_map.get(&(cx + dx, cz + dz)) {
                for b in bs { match b.kind {
                    EvidenceKind::Bed => beds += 1,
                    EvidenceKind::Glass => glass += 1,
                    EvidenceKind::Furnace | EvidenceKind::Smoker | EvidenceKind::BlastFurnace
                    | EvidenceKind::CraftingTable | EvidenceKind::EnchantingTable | EvidenceKind::Anvil
                    | EvidenceKind::BrewingStand | EvidenceKind::Stonecutter | EvidenceKind::Workstation => work += 1,
                    EvidenceKind::CommonPlanks => planks += 1,
                    EvidenceKind::Barrel | EvidenceKind::Chest | EvidenceKind::TrappedChest => storage += 1,
                    _ => {}
                }}
            }
        }}
        if beds >= 2 && glass > 0 && work >= 2 && planks >= 4 && storage > 0 {
            for dx in -1..=1 { for dz in -1..=1 { village_chunks.insert((cx + dx, cz + dz)); }}
        }
    }
    for a in &mut assessments {
        let local = block_map.get(&(a.chunk_x, a.chunk_z)).map(Vec::as_slice).unwrap_or(&[]);
        let has_village_override = local.iter().any(|b| matches!(b.kind,
            EvidenceKind::Crafter | EvidenceKind::Concrete | EvidenceKind::Terracotta));
        if village_chunks.contains(&(a.chunk_x, a.chunk_z)) && !has_village_override {
            a.family_mask = 0; a.family_count = 0; a.level = SuspicionLevel::Yellow;
            a.reasons.push("3x3 village pattern: color suppressed");
            a.score = (u16::from(a.score) * 35 / 100) as u8;
        }
    }

    // A large base may straddle a chunk border. Adjacent chunks lend score,
    // but never lend family identities or promote colors by themselves.
    let masks: BTreeMap<_, _> = assessments.iter().map(|a| ((a.chunk_x, a.chunk_z), a.family_mask)).collect();
    for assessment in &mut assessments {
        let mut neighbor_mask = 0u8;
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 { continue; }
                neighbor_mask |= masks
                    .get(&(assessment.chunk_x + dx, assessment.chunk_z + dz))
                    .copied()
                    .unwrap_or(0);
            }
        }
        let neighbor_families = neighbor_mask.count_ones() as u8;
        if neighbor_families > 0 {
            assessment.score = assessment.score.saturating_add(neighbor_families.saturating_mul(3)).min(100);
            assessment.reasons.push("supporting evidence in adjacent chunks");
        }
    }
    assessments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: i32, z: i32, kind: EvidenceKind) -> BlockObservation {
        BlockObservation { x, y: 20, z, kind }
    }


    #[test]
    fn typical_village_layout_is_not_blue_or_red() {
        let mut blocks = Vec::new();
        for x in 0..4 {
            blocks.push(block(x, 1, EvidenceKind::Barrel));
            blocks.push(block(x, 2, EvidenceKind::Chest));
            blocks.push(block(x, 3, EvidenceKind::Bed));
            blocks.push(block(x, 4, EvidenceKind::Glass));
            blocks.push(block(x, 5, EvidenceKind::CommonPlanks));
            blocks.push(block(x, 6, EvidenceKind::Furnace));
            blocks.push(block(x, 7, EvidenceKind::CraftingTable));
        }
        let village = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(matches!(village.level, SuspicionLevel::None | SuspicionLevel::Yellow));
        assert!(village.family_count <= 1);
    }

    #[test]
    fn six_chests_trigger_base_but_five_do_not() {
        let five: Vec<_> = (0..5).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        let six: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        assert!(!assess_chunk(0, 0, &five, ActivitySignals::default(), false).base_detected);
        assert!(assess_chunk(0, 0, &six, ActivitySignals::default(), false).base_detected);
    }

    #[test]
    fn two_nearby_barrels_trigger_base_but_one_does_not() {
        let one = [block(1, 1, EvidenceKind::Barrel)];
        let two = [block(1, 1, EvidenceKind::Barrel), block(4, 1, EvidenceKind::Barrel)];
        assert!(!assess_chunk(0, 0, &one, ActivitySignals::default(), false).base_detected);
        assert!(assess_chunk(0, 0, &two, ActivitySignals::default(), false).base_detected);
    }

    #[test]
    fn shulker_needs_nearby_storage() {
        let alone = [block(1, 1, EvidenceKind::ShulkerBox)];
        let together = [block(1, 1, EvidenceKind::ShulkerBox), block(3, 1, EvidenceKind::Barrel)];
        assert!(!assess_chunk(0, 0, &alone, ActivitySignals::default(), false).base_detected);
        assert!(assess_chunk(0, 0, &together, ActivitySignals::default(), false).base_detected);
    }

    #[test]
    fn geode_never_triggers_base_alone_and_only_supports_all_grown_chunk() {
        let grown_only = [
            block(1, 1, EvidenceKind::AmethystCluster),
            block(2, 1, EvidenceKind::AmethystCluster),
        ];
        let base_plus_grown = [
            block(1, 1, EvidenceKind::Chest),
            block(2, 1, EvidenceKind::Chest),
            block(3, 1, EvidenceKind::Chest),
            block(4, 1, EvidenceKind::Chest),
            block(5, 1, EvidenceKind::Chest),
            block(6, 1, EvidenceKind::Chest),
            block(7, 1, EvidenceKind::AmethystCluster),
        ];
        let base_plus_mixed = [
            block(1, 1, EvidenceKind::Chest),
            block(2, 1, EvidenceKind::Chest),
            block(3, 1, EvidenceKind::Chest),
            block(4, 1, EvidenceKind::Chest),
            block(5, 1, EvidenceKind::Chest),
            block(6, 1, EvidenceKind::Chest),
            block(7, 1, EvidenceKind::AmethystCluster),
            block(8, 1, EvidenceKind::AmethystSmallBud),
        ];
        let alone = assess_chunk(0, 0, &grown_only, ActivitySignals::default(), false);
        let grown = assess_chunk(0, 0, &base_plus_grown, ActivitySignals::default(), false);
        let mixed = assess_chunk(0, 0, &base_plus_mixed, ActivitySignals::default(), false);
        assert!(!alone.base_detected);
        assert!(grown.base_score > mixed.base_score);
    }

    #[test]
    fn high_specificity_redstone_can_trigger_farm_individually() {
        for kind in [
            EvidenceKind::Crafter,
            EvidenceKind::Repeater,
            EvidenceKind::Comparator,
            EvidenceKind::Observer,
            EvidenceKind::Dropper,
            EvidenceKind::Piston,
            EvidenceKind::StickyPiston,
        ] {
            let result = assess_chunk(0, 0, &[block(1, 1, kind)], ActivitySignals::default(), false);
            assert!(result.farm_detected, "{kind:?}");
        }
    }

    #[test]
    fn hopper_and_single_dispenser_do_not_trigger_farm() {
        for kind in [EvidenceKind::Hopper, EvidenceKind::Dispenser, EvidenceKind::RedstoneTorch] {
            let result = assess_chunk(0, 0, &[block(1, 1, kind)], ActivitySignals::default(), false);
            assert!(!result.farm_detected, "{kind:?}");
        }
    }

    #[test]
    fn dispenser_pair_triggers_farm() {
        let result = assess_chunk(0, 0, &[
            block(1, 1, EvidenceKind::Dispenser),
            block(2, 1, EvidenceKind::Dispenser),
        ], ActivitySignals::default(), false);
        assert!(result.farm_detected);
    }

    #[test]
    fn trial_chambers_metadata_reduces_score_without_erasing_player_evidence() {
        let chests: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        let result = assess_chunk(0, 0, &chests, ActivitySignals::default(), true);
        assert!(result.score > 0);
        assert!(result.base_detected);
    }

    #[test]
    fn spawners_and_tunnels_do_not_create_detections() {
        let result = assess_chunk(
            0, 0,
            &[block(1, 1, EvidenceKind::Spawner)],
            ActivitySignals { tunnel_pattern: true, player_nearby: true, observed_block_changes: 10 },
            false,
        );
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn repeated_observations_at_same_position_do_not_double_count() {
        let repeated = [
            block(1, 1, EvidenceKind::Barrel),
            block(1, 1, EvidenceKind::Barrel),
        ];
        let result = assess_chunk(0, 0, &repeated, ActivitySignals::default(), false);
        assert!(!result.base_detected);
    }
    #[test]
    fn blue_requires_two_independent_families() {
        let chests: Vec<_> = (0..12).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        let storage_only = assess_chunk(0, 0, &chests, ActivitySignals::default(), false);
        assert_eq!(storage_only.level, SuspicionLevel::Yellow);
        let mixed = [block(1, 1, EvidenceKind::Chest), block(2, 1, EvidenceKind::Chest),
            block(3, 1, EvidenceKind::Chest), block(4, 1, EvidenceKind::Chest),
            block(5, 1, EvidenceKind::Chest), block(6, 1, EvidenceKind::Chest),
            block(7, 1, EvidenceKind::Concrete)];
        assert!(assess_chunk(0, 0, &mixed, ActivitySignals::default(), false).family_count >= 2);
    }

    #[test]
    fn small_storage_and_redstone_base_is_blue_sensitive_yellow_precise() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(7, 1, EvidenceKind::Observer));
        let sensitive = assess_chunk_with_mode(0, 0, &blocks, ActivitySignals::default(), false, DetectionMode::Sensitive);
        let precise = assess_chunk_with_mode(0, 0, &blocks, ActivitySignals::default(), false, DetectionMode::Precise);
        assert_eq!(sensitive.level, SuspicionLevel::Blue);
        assert_eq!(precise.level, SuspicionLevel::Yellow);
    }

    #[test]
    fn precise_mode_requires_a_strong_trigger_for_blue() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.extend((0..24).map(|x| block(x, 2, EvidenceKind::CommonPlanks)));
        blocks.push(block(1, 3, EvidenceKind::RarePlanks));
        blocks.push(block(2, 3, EvidenceKind::RarePlanks));
        blocks.push(block(3, 3, EvidenceKind::Furnace));
        blocks.push(block(4, 3, EvidenceKind::CraftingTable));
        let sensitive = assess_chunk_with_mode(0, 0, &blocks, ActivitySignals::default(), false, DetectionMode::Sensitive);
        let precise = assess_chunk_with_mode(0, 0, &blocks, ActivitySignals::default(), false, DetectionMode::Precise);
        assert!(sensitive.score >= BLUE_SCORE_THRESHOLD);
        assert_eq!(sensitive.level, SuspicionLevel::Blue);
        assert!(!precise.strong_trigger);
        assert_eq!(precise.level, SuspicionLevel::Yellow);
    }

    #[test]
    fn concrete_and_crafter_weights_are_bounded() {
        let concrete = assess_chunk(0, 0, &[block(1, 1, EvidenceKind::Concrete)], ActivitySignals::default(), false);
        let crafter = assess_chunk(0, 0, &[block(1, 1, EvidenceKind::Crafter)], ActivitySignals::default(), false);
        assert_eq!(concrete.score, 12);
        assert_eq!(crafter.score, 10);
    }

    #[test]
    fn common_planks_are_weak_but_rare_planks_are_limited() {
        let common: Vec<_> = (0..40).map(|x| block(x, 1, EvidenceKind::CommonPlanks)).collect();
        let rare: Vec<_> = (0..40).map(|x| block(x, 1, EvidenceKind::RarePlanks)).collect();
        assert!(assess_chunk(0, 0, &common, ActivitySignals::default(), false).score <= 24);
        assert_eq!(assess_chunk(0, 0, &rare, ActivitySignals::default(), false).score, 4);
    }

    #[test]
    fn trial_pattern_penalizes_natural_evidence_but_keeps_strong_player_signal() {
        let natural = [
            BlockObservation { x: 1, y: -30, z: 1, kind: EvidenceKind::TrialSpawner },
            BlockObservation { x: 2, y: -30, z: 1, kind: EvidenceKind::Vault },
            BlockObservation { x: 3, y: -30, z: 1, kind: EvidenceKind::TuffBricks },
            BlockObservation { x: 4, y: -30, z: 1, kind: EvidenceKind::TuffBricks },
            BlockObservation { x: 5, y: -30, z: 1, kind: EvidenceKind::CopperBulb },
            BlockObservation { x: 6, y: -30, z: 1, kind: EvidenceKind::CopperBulb },
        ];
        let result = assess_chunk(0, 0, &natural, ActivitySignals::default(), false);
        assert!(result.reasons.iter().any(|r| r.contains("Trial Chambers")));
        assert_eq!(result.score, 0);
    }

    #[test]
    fn red_requires_three_families_in_a_single_assessment() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(7, 1, EvidenceKind::Crafter));
        blocks.push(block(8, 1, EvidenceKind::Concrete));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.family_count, 3);
        assert_eq!(result.level, SuspicionLevel::Red);
    }

    #[test]
    fn scenario_village_is_suppressed_to_yellow() {
        let mut blocks: Vec<_> = (0..20)
            .map(|x| block(x, 1, EvidenceKind::CommonPlanks))
            .collect();
        blocks.push(block(2, 2, EvidenceKind::Chest));
        blocks.push(block(3, 2, EvidenceKind::Furnace));
        blocks.push(block(4, 2, EvidenceKind::CraftingTable));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), true);
        assert!(matches!(result.level, SuspicionLevel::None | SuspicionLevel::Yellow));
        assert!(result.family_count <= 1);
    }

    #[test]
    fn scenario_abandoned_mineshaft_does_not_trigger_from_spawner_and_loot() {
        let blocks = [
            block(1, 1, EvidenceKind::Spawner),
            block(2, 1, EvidenceKind::Chest),
            block(3, 1, EvidenceKind::CommonPlanks),
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), true);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn scenario_trial_chamber_pattern_is_not_a_base() {
        let blocks = [
            BlockObservation { x: 1, y: -30, z: 1, kind: EvidenceKind::TrialSpawner },
            BlockObservation { x: 2, y: -30, z: 1, kind: EvidenceKind::Vault },
            BlockObservation { x: 3, y: -30, z: 1, kind: EvidenceKind::TuffBricks },
            BlockObservation { x: 4, y: -30, z: 1, kind: EvidenceKind::TuffBricks },
            BlockObservation { x: 5, y: -30, z: 1, kind: EvidenceKind::CopperBulb },
            BlockObservation { x: 6, y: -30, z: 1, kind: EvidenceKind::CopperBulb },
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn scenario_small_base_with_storage_automation_and_concrete_is_red() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(7, 1, EvidenceKind::Crafter));
        blocks.push(block(8, 1, EvidenceKind::Concrete));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::Red);
    }

    #[test]
    fn scenario_large_base_split_across_neighbor_chunks_does_not_borrow_families() {
        let mut blocks: Vec<_> = (0..11)
            .map(|x| BlockObservation { x, y: 20, z: 1, kind: EvidenceKind::Chest })
            .collect();
        blocks.push(BlockObservation { x: 17, y: 20, z: 1, kind: EvidenceKind::Crafter });
        blocks.push(BlockObservation { x: 18, y: 20, z: 1, kind: EvidenceKind::Concrete });
        let results = assess_loaded_observations(&blocks, &BTreeSet::new());
        let left = results.iter().find(|a| a.chunk_x == 0).unwrap();
        assert_eq!(left.family_count, 1);
        assert_ne!(left.level, SuspicionLevel::Red);
    }

    #[test]
    fn common_planks_do_not_create_a_construction_family() {
        let blocks: Vec<_> = (0..10).map(|x| block(x, 1, EvidenceKind::CommonPlanks)).collect();
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.family_count, 0);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn two_barrels_and_ten_common_planks_stay_low_confidence() {
        let mut blocks = vec![block(1, 1, EvidenceKind::Barrel), block(4, 1, EvidenceKind::Barrel)];
        blocks.extend((5..15).map(|x| block(x, 2, EvidenceKind::CommonPlanks)));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.family_count, 1);
        assert_ne!(result.level, SuspicionLevel::Blue);
    }

    #[test]
    fn abandoned_mineshaft_rail_web_pattern_is_penalized() {
        let mut blocks = Vec::new();
        for x in 0..8 { blocks.push(BlockObservation { x, y: 20, z: 1, kind: EvidenceKind::Rail }); }
        for x in 0..3 { blocks.push(BlockObservation { x, y: 20, z: 2, kind: EvidenceKind::Cobweb }); }
        for x in 0..10 { blocks.push(BlockObservation { x, y: 20, z: 3, kind: EvidenceKind::CommonPlanks }); }
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.reasons.iter().any(|r| r.contains("mineshaft")));
        assert_ne!(result.level, SuspicionLevel::Red);
    }

    #[test]
    fn jungle_temple_tripwire_dispenser_piston_pattern_is_penalized() {
        let mut blocks = Vec::new();
        for x in 0..6 { blocks.push(block(x, 1, EvidenceKind::MossyStone)); }
        for x in 0..2 { blocks.push(block(x, 2, EvidenceKind::Tripwire)); }
        blocks.push(block(8, 1, EvidenceKind::Dispenser));
        blocks.push(block(9, 1, EvidenceKind::Piston));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.reasons.iter().any(|r| r.contains("jungle temple")));
        assert_ne!(result.level, SuspicionLevel::Red);
    }

    #[test]
    fn village_pattern_spread_across_three_chunks_is_suppressed() {
        let mut blocks = vec![
            BlockObservation { x: 1, y: 64, z: 1, kind: EvidenceKind::Bed },
            BlockObservation { x: 2, y: 64, z: 1, kind: EvidenceKind::Bed },
            BlockObservation { x: 3, y: 64, z: 1, kind: EvidenceKind::CommonPlanks },
            BlockObservation { x: 4, y: 64, z: 1, kind: EvidenceKind::CommonPlanks },
            BlockObservation { x: 5, y: 64, z: 1, kind: EvidenceKind::CommonPlanks },
            BlockObservation { x: 6, y: 64, z: 1, kind: EvidenceKind::CommonPlanks },
            BlockObservation { x: 17, y: 64, z: 1, kind: EvidenceKind::Glass },
            BlockObservation { x: 18, y: 64, z: 1, kind: EvidenceKind::Furnace },
            BlockObservation { x: 19, y: 64, z: 1, kind: EvidenceKind::CraftingTable },
        ];
        for x in [33, 34, 35] {
            blocks.push(BlockObservation { x, y: 64, z: 1, kind: EvidenceKind::Barrel });
        }
        let results = assess_loaded_observations(&blocks, &BTreeSet::new());
        let storage_chunk = results.iter().find(|a| a.chunk_x == 2).unwrap();
        assert_ne!(storage_chunk.level, SuspicionLevel::Blue);
        assert_ne!(storage_chunk.level, SuspicionLevel::Red);
        assert_eq!(storage_chunk.family_count, 0);
    }

    #[test]
    fn scenario_sky_build_is_a_single_yellow_construction_signal() {
        let result = assess_chunk(
            0, 0,
            &[block(1, 1, EvidenceKind::SkyBuild)],
            ActivitySignals::default(),
            false,
        );
        assert_eq!(result.level, SuspicionLevel::Yellow);
    }

    #[test]
    fn occupied_container_entities_are_supporting_storage_evidence() {
        let blocks = [
            block(1, 1, EvidenceKind::FilledContainer),
            block(2, 1, EvidenceKind::FilledContainer),
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.family_count, 0);
        assert!(result.score <= 2);
    }

    #[test]
    fn two_families_with_a_strong_trigger_need_temporal_confirmation_for_red() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(7, 1, EvidenceKind::Concrete));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.family_count, 2);
        assert!(result.strong_trigger);
        assert_eq!(result.level, SuspicionLevel::Blue);
    }

}
