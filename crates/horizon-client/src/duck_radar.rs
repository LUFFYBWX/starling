//! Duck Radar classification core.
//!
//! Base and farm evidence are classified separately, then exposed as one chunk
//! assessment. Only observations from already-loaded client chunks may be fed here.
use std::collections::{BTreeMap, BTreeSet};

/// Block families relevant to the integrated Base/Farm radar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockObservation {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: EvidenceKind,
}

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
    _activity: ActivitySignals,
    in_trial_chamber: bool,
) -> ChunkAssessment {
    if in_trial_chamber {
        return ChunkAssessment::excluded(chunk_x, chunk_z);
    }

    let mut unique = BTreeMap::new();
    for block in observations {
        if block.x.div_euclid(16) == chunk_x && block.z.div_euclid(16) == chunk_z {
            unique.insert((block.x, block.y, block.z), block.kind);
        }
    }

    let blocks: Vec<BlockObservation> = unique
        .iter()
        .map(|(&(x, y, z), &kind)| BlockObservation { x, y, z, kind })
        .collect();
    let mut counts = BTreeMap::<EvidenceKind, usize>::new();
    for block in &blocks {
        *counts.entry(block.kind).or_default() += 1;
    }
    let total = blocks.iter().filter(|b| b.kind != EvidenceKind::Spawner).count();

    // --- Base classification: storage is the primary trigger. ---
    let chests = count(&counts, EvidenceKind::Chest)
        + count(&counts, EvidenceKind::TrappedChest);
    let barrels: Vec<_> = blocks.iter().filter(|b| b.kind == EvidenceKind::Barrel).copied().collect();
    let shulkers: Vec<_> = blocks.iter().filter(|b| b.kind == EvidenceKind::ShulkerBox).copied().collect();
    let storage: Vec<_> = blocks
        .iter()
        .filter(|b| matches!(
            b.kind,
            EvidenceKind::Chest
                | EvidenceKind::TrappedChest
                | EvidenceKind::Barrel
                | EvidenceKind::EnderChest
        ))
        .copied()
        .collect();
    let barrel_cluster = has_close_pair(&barrels, 6);
    let shulker_with_storage = has_nearby_pair(&shulkers, &storage, 8);

    let base_trigger = chests > 5 || barrel_cluster || shulker_with_storage;
    let mut base_score: usize = 0;
    let mut reasons = Vec::new();

    if chests > 5 {
        base_score += 25;
        reasons.push("more than five chests in one chunk");
    }
    if barrel_cluster {
        base_score += 22;
        reasons.push("nearby barrel cluster");
    }
    if shulker_with_storage {
        base_score += 25;
        reasons.push("shulker box beside storage");
    }

    // Supporting storage/work-area evidence never triggers a base by itself.
    let hoppers = count(&counts, EvidenceKind::Hopper);
    if base_trigger && hoppers > 0 {
        base_score += (hoppers.min(4) * 2) as usize;
        reasons.push("hoppers supporting storage");
    }
    let work_area = count(&counts, EvidenceKind::Furnace)
        + count(&counts, EvidenceKind::Smoker)
        + count(&counts, EvidenceKind::BlastFurnace)
        + count(&counts, EvidenceKind::CraftingTable)
        + count(&counts, EvidenceKind::EnchantingTable)
        + count(&counts, EvidenceKind::Anvil)
        + count(&counts, EvidenceKind::BrewingStand)
        + count(&counts, EvidenceKind::Stonecutter)
        + count(&counts, EvidenceKind::Workstation);
    if base_trigger && work_area >= 2 {
        base_score += 5;
        reasons.push("nearby work-area blocks");
    }

    // A grown geode is corroboration only. Any observed immature crystal
    // conservatively invalidates the geode signal for this chunk.
    let grown = count(&counts, EvidenceKind::AmethystCluster);
    let immature = count(&counts, EvidenceKind::AmethystSmallBud)
        + count(&counts, EvidenceKind::AmethystMediumBud)
        + count(&counts, EvidenceKind::AmethystLargeBud);
    if base_trigger && grown > 0 && immature == 0 {
        base_score += 5;
        reasons.push("fully grown amethyst geode supporting nearby base evidence");
    }

    // --- Farm classification: non-natural redstone machinery is the trigger. ---
    let crafters = count(&counts, EvidenceKind::Crafter);
    let repeaters = count(&counts, EvidenceKind::Repeater);
    let comparators = count(&counts, EvidenceKind::Comparator);
    let observers = count(&counts, EvidenceKind::Observer);
    let droppers = count(&counts, EvidenceKind::Dropper);
    let pistons = count(&counts, EvidenceKind::Piston) + count(&counts, EvidenceKind::StickyPiston);
    let dispensers = count(&counts, EvidenceKind::Dispenser);
    let redstone_torches = count(&counts, EvidenceKind::RedstoneTorch);

    // These components do not occur in ordinary generated structures and are
    // strong enough to trigger a farm candidate individually.
    let strong_components = crafters + repeaters + comparators + observers + droppers + pistons;
    // Dispensers can occur in generated temples; require a pair or corroboration.
    let dispenser_trigger = dispensers >= 2 || (dispensers > 0 && strong_components > 0);
    let farm_detected = strong_components > 0 || dispenser_trigger;
    let mut farm_score: usize = 0;
    if crafters > 0 {
        farm_score += 22;
        reasons.push("crafter component");
    }
    if strong_components > 0 {
        farm_score += 15;
        reasons.push("artificial redstone component");
    }
    if dispenser_trigger {
        farm_score += 12;
        reasons.push("dispenser/ejector mechanism group");
    }
    let component_families = [
        repeaters > 0,
        comparators > 0,
        observers > 0,
        droppers > 0,
        pistons > 0,
        dispensers > 0,
        crafters > 0,
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if component_families >= 2 {
        farm_score += 5;
        reasons.push("multiple redstone component types");
    }
    if strong_components + dispensers >= 4 {
        farm_score += 5;
        reasons.push("dense redstone machinery");
    }
    // Hoppers and redstone torches intentionally cannot trigger Farm alone.
    let _supporting_redstone = hoppers + redstone_torches;

    let base_score = base_score.min(100) as u8;
    let farm_score = farm_score.min(100) as u8;
    let score = base_score.max(farm_score);
    ChunkAssessment {
        chunk_x,
        chunk_z,
        score,
        level: SuspicionLevel::from_score(score),
        observations: total,
        base_detected: base_trigger,
        farm_detected,
        base_score,
        farm_score,
        reasons,
    }
}

/// Group loaded-world observations by chunk. The caller supplies chunks that
/// belong to Trial Chambers so generated storage is not mistaken for a base.
pub fn assess_loaded_observations(
    observations: &[BlockObservation],
    trial_chambers: &BTreeSet<(i32, i32)>,
) -> Vec<ChunkAssessment> {
    let mut chunks = BTreeMap::<(i32, i32), Vec<BlockObservation>>::new();
    for block in observations {
        let key = (block.x.div_euclid(16), block.z.div_euclid(16));
        chunks.entry(key).or_default().push(*block);
    }
    chunks
        .into_iter()
        .map(|((cx, cz), blocks)| {
            assess_chunk(
                cx,
                cz,
                &blocks,
                ActivitySignals::default(),
                trial_chambers.contains(&(cx, cz)),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: i32, z: i32, kind: EvidenceKind) -> BlockObservation {
        BlockObservation { x, y: 20, z, kind }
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
    fn trial_chambers_are_excluded() {
        let result = assess_chunk(0, 0, &[block(1, 1, EvidenceKind::Barrel)],
            ActivitySignals::default(), true);
        assert_eq!(result.level, SuspicionLevel::None);
        assert!(!result.base_detected);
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
}
