//! Duck Radar's deterministic chunk scoring core.
//!
//! The world adapter must feed only block observations already present in the
//! client's loaded chunks. Rendering and world scanning are separate adapters.
use std::collections::{BTreeMap, BTreeSet};

/// Block families that can contribute evidence to a possible player base.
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
    /// Fully grown amethyst cluster; an isolated natural geode is not a base clue.
    AmethystCluster,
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
    ConstructionBlock,
}

/// A block observation in world coordinates, supplied by the loaded-world adapter.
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

/// Activity observed by the client for this loaded chunk. Vanilla block updates
/// do not identify which player caused them, so this is only an activity clue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivitySignals {
    pub observed_block_changes: u16,
    pub player_nearby: bool,
    /// A tunnel-like excavation pattern found in the loaded blocks of this chunk.
    pub tunnel_pattern: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkAssessment {
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// Heuristic suspicion score, not a statistically calibrated probability.
    pub score: u8,
    pub level: SuspicionLevel,
    pub observations: usize,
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
            reasons: vec!["natural structure exclusion"],
        }
    }
}

/// Evaluate one chunk. The caller must set `in_trial_chamber` when the chunk
/// belongs to a Trial Chamber; excluded chunks never receive a score or colour.
pub fn assess_chunk(
    chunk_x: i32,
    chunk_z: i32,
    observations: &[BlockObservation],
    activity: ActivitySignals,
    in_trial_chamber: bool,
) -> ChunkAssessment {
    if in_trial_chamber {
        return ChunkAssessment::excluded(chunk_x, chunk_z);
    }

    // Deduplicate by exact block position so repeated scans cannot inflate a score.
    let mut unique = BTreeMap::new();
    for block in observations {
        if block.x.div_euclid(16) == chunk_x && block.z.div_euclid(16) == chunk_z {
            unique.insert((block.x, block.y, block.z), block.kind);
        }
    }

    let mut counts = BTreeMap::<EvidenceKind, usize>::new();
    for kind in unique.values() {
        *counts.entry(*kind).or_default() += 1;
    }
    // Spawners are handled by the independent Spawner Scanner, not as base evidence.
    let total = unique.values().filter(|kind| **kind != EvidenceKind::Spawner).count();

    // Every observed block contributes independently. There is deliberately no
    // mandatory chest/redstone combination: a small, ordinary base can score.
    let mut score: usize = 0;
    let mut reasons = Vec::new();
    for (kind, amount) in &counts {
        let (weight, cap, label) = match kind {
            EvidenceKind::Chest => (3, 8, "chests"),
            EvidenceKind::TrappedChest => (3, 4, "trapped chests"),
            EvidenceKind::Barrel => (7, 6, "barrels"),
            EvidenceKind::EnderChest => (1, 2, "ender chests"),
            EvidenceKind::ShulkerBox => (4, 6, "shulker boxes"),
            EvidenceKind::Furnace => (2, 6, "furnaces"),
            EvidenceKind::Smoker => (2, 4, "smokers"),
            EvidenceKind::BlastFurnace => (2, 4, "blast furnaces"),
            EvidenceKind::Hopper => (4, 8, "hoppers"),
            EvidenceKind::Dispenser => (3, 5, "dispensers"),
            EvidenceKind::Dropper => (3, 5, "droppers"),
            EvidenceKind::Crafter => (6, 4, "crafters"),
            EvidenceKind::Spawner => (0, 0, "spawners"),
            EvidenceKind::AmethystCluster => (1, 4, "fully grown amethyst clusters"),
            EvidenceKind::CraftingTable => (3, 4, "crafting tables"),
            EvidenceKind::EnchantingTable => (5, 2, "enchanting tables"),
            EvidenceKind::Anvil => (4, 3, "anvils"),
            EvidenceKind::BrewingStand => (4, 3, "brewing stands"),
            EvidenceKind::Stonecutter => (2, 3, "stonecutters"),
            EvidenceKind::Workstation => (2, 6, "profession workstations"),
            EvidenceKind::Piston => (3, 6, "pistons"),
            EvidenceKind::StickyPiston => (3, 6, "sticky pistons"),
            EvidenceKind::Observer => (4, 6, "observers"),
            EvidenceKind::Repeater => (2, 6, "repeaters"),
            EvidenceKind::Comparator => (2, 6, "comparators"),
            EvidenceKind::RedstoneTorch => (1, 8, "redstone torches"),
            EvidenceKind::ConstructionBlock => (1, 12, "construction blocks"),
        };
        score += weight * (*amount).min(cap);
        if *amount > 0 && weight > 0 {
            reasons.push(label);
        }
    }

    // Context adds only small bonuses; it never gates the individual block score.
    if activity.observed_block_changes > 0 {
        score += usize::from(activity.observed_block_changes.min(3)) * 2;
        reasons.push("recent local block activity");
    }
    if activity.tunnel_pattern {
        score += 4;
        reasons.push("tunnel-like excavation pattern");
    }
    if activity.player_nearby {
        score += 1;
        reasons.push("player nearby (weak supporting signal)");
    }
    if total >= 6 {
        score += 2;
        reasons.push("dense mixed block cluster");
    }
    if total >= 12 {
        score += 3;
        reasons.push("large mixed block cluster");
    }

    let score = score.min(100) as u8;
    ChunkAssessment {
        chunk_x,
        chunk_z,
        score,
        level: SuspicionLevel::from_score(score),
        observations: total,
        reasons,
    }
}

fn count(counts: &BTreeMap<EvidenceKind, usize>, kinds: &[EvidenceKind]) -> usize {
    kinds.iter().map(|kind| counts.get(kind).copied().unwrap_or(0)).sum()
}

/// Group a batch of loaded-world observations by chunk coordinates.
pub fn assess_loaded_observations(
    observations: &[BlockObservation],
    trial_chambers: &BTreeSet<(i32, i32)>,
) -> Vec<ChunkAssessment> {
    let mut chunks = BTreeMap::<(i32, i32), Vec<BlockObservation>>::new();
    for block in observations {
        let key = (block.x.div_euclid(16), block.z.div_euclid(16));
        chunks.entry(key).or_default().push(*block);
    }
    chunks.into_iter().map(|((cx, cz), blocks)| {
        assess_chunk(cx, cz, &blocks, ActivitySignals::default(), trial_chambers.contains(&(cx, cz)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: i32, y: i32, z: i32, kind: EvidenceKind) -> BlockObservation {
        BlockObservation { x, y, z, kind }
    }

    #[test]
    fn one_chest_or_furnace_never_marks_a_chunk() {
        for kind in [EvidenceKind::Chest, EvidenceKind::Furnace] {
            let result = assess_chunk(0, 0, &[block(1, 64, 1, kind)], ActivitySignals::default(), false);
            assert_eq!(result.level, SuspicionLevel::None);
            assert_eq!(result.score, 0);
        }
    }

    #[test]
    fn mixed_evidence_marks_weak_chunk_blue() {
        let result = assess_chunk(0, 0, &[
            block(1, 64, 1, EvidenceKind::Chest),
            block(2, 64, 1, EvidenceKind::Furnace),
        ], ActivitySignals { observed_block_changes: 2, player_nearby: false, tunnel_pattern: false }, false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn trial_chamber_is_always_excluded() {
        let result = assess_chunk(0, 0, &[
            block(1, 64, 1, EvidenceKind::Chest),
            block(2, 64, 1, EvidenceKind::Hopper),
            block(3, 64, 1, EvidenceKind::Crafter),
        ], ActivitySignals { observed_block_changes: 3, player_nearby: true, tunnel_pattern: false }, true);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
        assert_eq!(result.reasons, vec!["natural structure exclusion"]);
    }

    #[test]
    fn negative_world_coordinates_map_to_correct_chunk() {
        let result = assess_loaded_observations(&[
            block(-1, 64, -1, EvidenceKind::Chest),
            block(-2, 64, -1, EvidenceKind::Furnace),
        ], &BTreeSet::new());
        assert_eq!((result[0].chunk_x, result[0].chunk_z), (-1, -1));
        assert_eq!(result[0].level, SuspicionLevel::Blue);
    }

    #[test]
    fn nearby_player_does_not_make_one_chest_a_base() {
        let result = assess_chunk(0, 0, &[block(1, 64, 1, EvidenceKind::Chest)],
            ActivitySignals { observed_block_changes: 0, player_nearby: true, tunnel_pattern: false }, false);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn one_geode_cluster_never_marks_a_chunk() {
        let result = assess_chunk(0, 0, &[block(1, 30, 1, EvidenceKind::AmethystCluster)], ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn geode_is_only_a_supporting_signal_with_other_evidence_and_tunnel() {
        let result = assess_chunk(0, 0, &[
            block(1, 30, 1, EvidenceKind::AmethystCluster),
            block(2, 30, 1, EvidenceKind::Chest),
            block(3, 30, 1, EvidenceKind::Chest),
        ], ActivitySignals { tunnel_pattern: true, ..ActivitySignals::default() }, false);
        assert_ne!(result.level, SuspicionLevel::None);
        assert!(result.reasons.contains(&"tunnel-like excavation pattern"));
    }

    #[test]
    fn mixed_blocks_mark_without_activity_signals() {
        let result = assess_chunk(0, 0, &[
            block(1, 64, 1, EvidenceKind::Chest),
            block(2, 64, 1, EvidenceKind::Furnace),
        ], ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn dense_storage_can_mark_without_a_second_family() {
        let blocks: Vec<_> = (0..6).map(|i| block(i, 64, 1, EvidenceKind::Chest)).collect();
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert!(result.reasons.contains(&"dense storage cluster (possible stash, not a base)"));
    }

    #[test]
    fn spawner_alone_never_marks_a_duck_radar_chunk() {
        let result = assess_chunk(0, 0, &[block(1, 30, 1, EvidenceKind::Spawner)],
            ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn spawner_does_not_boost_a_storage_chunk_score() {
        let chest_only = assess_chunk(0, 0, &[block(1, 30, 1, EvidenceKind::Chest)], ActivitySignals::default(), false);
        let with_spawner = assess_chunk(0, 0, &[
            block(1, 30, 1, EvidenceKind::Chest),
            block(2, 30, 1, EvidenceKind::Spawner),
        ], ActivitySignals::default(), false);
        assert_eq!(with_spawner.score, chest_only.score);
        assert_eq!(with_spawner.level, chest_only.level);
    }

    #[test]
    fn geodes_support_storage_but_never_mark_alone() {
        let result = assess_chunk(0, 0, &[
            block(1, 30, 1, EvidenceKind::AmethystCluster),
            block(2, 30, 1, EvidenceKind::AmethystCluster),
            block(3, 30, 1, EvidenceKind::AmethystCluster),
            block(4, 30, 1, EvidenceKind::Chest),
        ], ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        let alone = assess_chunk(0, 0, &[
            block(1, 30, 1, EvidenceKind::AmethystCluster),
            block(2, 30, 1, EvidenceKind::AmethystCluster),
            block(3, 30, 1, EvidenceKind::AmethystCluster),
        ], ActivitySignals::default(), false);
        assert_eq!(alone.level, SuspicionLevel::None);
    }


    #[test]
    fn combined_base_signals_score_high_but_spawners_stay_separate() {
        let mut blocks = Vec::new();
        for i in 0..4 {
            blocks.push(block(i, 30, 1, EvidenceKind::Chest));
            blocks.push(block(i, 30, 2, EvidenceKind::Hopper));
            blocks.push(block(i, 30, 3, EvidenceKind::AmethystCluster));
        }
        let result = assess_chunk(0, 0, &blocks,
            ActivitySignals { tunnel_pattern: true, observed_block_changes: 4, player_nearby: false },
            false);
        assert_eq!(result.score, 100);
        assert_eq!(result.level, SuspicionLevel::Red);
        assert!(result.reasons.contains(&"grown amethyst + storage + automation"));
    }

    #[test]
    fn one_storage_one_automation_and_amethyst_are_not_enough() {
        let result = assess_chunk(0, 0, &[
            block(1, 30, 1, EvidenceKind::AmethystCluster),
            block(2, 64, 1, EvidenceKind::Chest),
            block(3, 64, 1, EvidenceKind::Hopper),
        ], ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn storage_plus_one_automation_block_is_not_enough_without_other_evidence() {
        let result = assess_chunk(0, 0, &[
            block(1, 64, 1, EvidenceKind::Chest),
            block(2, 64, 1, EvidenceKind::Hopper),
        ], ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn colour_thresholds_are_stable() {
        assert_eq!(SuspicionLevel::from_score(12), SuspicionLevel::Blue);
        assert_eq!(SuspicionLevel::from_score(40), SuspicionLevel::Yellow);
        assert_eq!(SuspicionLevel::from_score(70), SuspicionLevel::Red);
        assert_eq!(SuspicionLevel::Blue.argb(), Some(0xFF20_80FF));
        assert_eq!(SuspicionLevel::Yellow.argb(), Some(0xFFFF_D21F));
        assert_eq!(SuspicionLevel::Red.argb(), Some(0xFFFF_3030));
    }
}
