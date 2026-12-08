//! Duck Radar evidence-based chunk classification.
//! All observations are derived from client-loaded chunk data only.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceKind {
    Chest, TrappedChest, Barrel, EnderChest, ShulkerBox, IronTrapdoor, CommonPlanks, RarePlanks, QuartzBlock, SkyBuild,
    TrialSpawner, Vault, TuffBricks, CopperBulb,
    Furnace, Smoker, BlastFurnace, Hopper, Dispenser, Dropper, Crafter, Spawner,
    AmethystCluster, AmethystSmallBud, AmethystMediumBud, AmethystLargeBud, BuddingAmethyst,
    CraftingTable, EnchantingTable, Anvil, BrewingStand, Stonecutter, Workstation,
    Piston, StickyPiston, Observer, Repeater, Comparator, RedstoneTorch,
    Concrete, Glass, StainedGlass, Sign, HangingSign, Banner, Bed, ItemFrame, GlowItemFrame,
    Torch, Lantern, Chain, Carpet, Wool, Terracotta,
    /// Kept for compatibility with older adapters; no longer scores.
    ConstructionBlock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockObservation { pub x: i32, pub y: i32, pub z: i32, pub kind: EvidenceKind }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceFamily { Storage, RedstoneFarm, Construction, Lighting, Furniture }

impl EvidenceFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::Storage => "armazenamento",
            Self::RedstoneFarm => "redstone/farm",
            Self::Construction => "construção",
            Self::Lighting => "iluminação",
            Self::Furniture => "mobília",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub family: EvidenceFamily,
    pub weight: u8,
    pub position: [i32; 3],
    pub strong: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarMode { Precise, Sensitive }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadarSettings {
    pub mode: RadarMode,
    /// Per-block weight overrides. Empty uses the documented estimated defaults.
    pub weights: BTreeMap<EvidenceKind, u8>,
    /// Per-family cap overrides. Empty uses family_cap for every family.
    pub family_caps: BTreeMap<EvidenceFamily, u8>,
    pub family_cap: u8,
    pub neighbor_weight_percent: u8,
    pub promote_scans: u8,
    pub demote_margin: u8,
    pub yellow_threshold: u8,
    pub blue_threshold: u8,
    pub red_threshold: u8,
    /// Optional world seed. Exact structure prediction is only possible when a
    /// compatible local structure-placement implementation is available.
    pub seed: Option<i64>,
    /// Per-kind fast-trigger count limits. Defaults are inspired by the user-provided reference list.
    pub fast_limits: BTreeMap<EvidenceKind, u16>,
    /// Per-dimension vertical scan bounds (min_y, max_y), inclusive.
    pub y_ranges: BTreeMap<DimensionHint, (i32, i32)>,
    /// Passable blocks (torches/fluids) are ignored unless explicitly enabled.
    pub include_passable: bool,
    pub above_surface_min_offset: i32,
    pub above_surface_max_offset: i32,
    /// Anchor band, not a hard vertical boundary for the whole structure.
    pub trial_chamber_y_min: i32,
    pub trial_chamber_y_max: i32,
    /// Extra vertical tolerance around the preferred anchor band.
    pub trial_chamber_y_padding: i32,
}

impl Default for RadarSettings {
    fn default() -> Self {
        Self {
            mode: RadarMode::Precise, weights: BTreeMap::new(),
            family_caps: [
                (EvidenceFamily::Storage, 25), (EvidenceFamily::RedstoneFarm, 30),
                (EvidenceFamily::Construction, 30), (EvidenceFamily::Lighting, 15),
                (EvidenceFamily::Furniture, 15),
            ].into_iter().collect(),
            family_cap: 35, neighbor_weight_percent: 20,
            promote_scans: 3, demote_margin: 8, yellow_threshold: 10,
            blue_threshold: 25, red_threshold: 30, seed: None,
            fast_limits: default_fast_limits(),
            y_ranges: [
                (DimensionHint::Overworld, (-64, 319)),
                (DimensionHint::Nether, (0, 127)),
                (DimensionHint::End, (0, 255)),
                (DimensionHint::Other, (-64, 319)),
            ].into_iter().collect(),
            include_passable: false,
            above_surface_min_offset: 5,
            above_surface_max_offset: 128,
            trial_chamber_y_min: -40,
            trial_chamber_y_max: -20,
            trial_chamber_y_padding: 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NaturalContext {
    /// Estimated probability (0..100) that this chunk is dominated by a
    /// naturally generated structure. Prefer structure metadata when present.
    pub structure_probability: u8,
    pub trial_chamber_probability: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DimensionHint { Overworld, Nether, End, Other }

/// Starting trigger thresholds based on the examples supplied in the task.
/// They are not claimed to be measured values from Trouser-Streak.
pub fn default_fast_limits() -> BTreeMap<EvidenceKind, u16> {
    use EvidenceKind::*;
    [
        (Concrete, 1), (Crafter, 1), (RarePlanks, 1), (CommonPlanks, 32), (TrappedChest, 2), (IronTrapdoor, 2),
        (CraftingTable, 4), (BrewingStand, 4), (EnderChest, 4),
        (QuartzBlock, 12), (Furnace, 12), (Bed, 12), (RedstoneTorch, 12), (Hopper, 12),
    ].into_iter().collect()
}


/// Blocks accepted as natural terrain when deriving a ground reference.
/// This whitelist intentionally excludes leaves, logs, ice, snow layers and player blocks.
pub fn is_natural_ground_block(name: &str) -> bool {
    matches!(name,
        "minecraft:grass_block" | "minecraft:dirt" | "minecraft:coarse_dirt"
        | "minecraft:rooted_dirt" | "minecraft:podzol" | "minecraft:mycelium"
        | "minecraft:stone" | "minecraft:deepslate" | "minecraft:tuff"
        | "minecraft:calcite" | "minecraft:dripstone_block" | "minecraft:granite"
        | "minecraft:diorite" | "minecraft:andesite" | "minecraft:gravel"
        | "minecraft:sand" | "minecraft:red_sand" | "minecraft:clay"
        | "minecraft:terracotta" | "minecraft:netherrack" | "minecraft:basalt"
        | "minecraft:blackstone" | "minecraft:end_stone" | "minecraft:soul_sand"
        | "minecraft:soul_soil" | "minecraft:mud" | "minecraft:muddy_mangrove_roots"
        | "minecraft:snow_block")
}

/// Whether an evidence block lies in the configured band above natural terrain.
pub fn is_above_natural_surface(block_y: i32, ground_y: i32, settings: &RadarSettings) -> bool {
    let offset = block_y - ground_y;
    (settings.above_surface_min_offset..=settings.above_surface_max_offset).contains(&offset)
}

/// Coarse fallback only. These biome/dimension/height weights are estimates,
/// not structure-placement predictions. Known structure metadata should win.
pub fn estimate_natural_context(
    dimension: DimensionHint, biome_id: &str, y: i32, has_structure_metadata: bool,
) -> NaturalContext {
    if has_structure_metadata { return NaturalContext { structure_probability: 100, ..NaturalContext::default() }; }
    let biome = biome_id.to_ascii_lowercase();
    let mut probability: u8 = match dimension {
        DimensionHint::Overworld => {
            let mut value = 0;
            if y < 0 { value += 10; }
            if y < 48 { value += 5; }
            if ["ocean", "desert", "jungle", "badlands", "taiga", "mushroom"]
                .iter().any(|hint| biome.contains(hint)) { value += 10; }
            value
        }
        DimensionHint::Nether => {
            let mut value = 20;
            if (30..=120).contains(&y) { value += 10; }
            if biome.contains("basalt") || biome.contains("soul_sand") { value += 10; }
            value
        }
        DimensionHint::End => 25,
        DimensionHint::Other => 10,
    };
    probability = probability.min(60);
    NaturalContext { structure_probability: probability, ..NaturalContext::default() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivitySignals {
    pub observed_block_changes: u16,
    pub player_nearby: bool,
    pub tunnel_pattern: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspicionLevel { None, Blue, Yellow, Red }

impl SuspicionLevel {
    pub fn from_score(score: u8) -> Self {
        match score { 30..=100 => Self::Red, 25..=29 => Self::Blue, 10..=24 => Self::Yellow, _ => Self::None }
    }
    pub fn argb(self) -> Option<u32> {
        match self {
            Self::None => None, Self::Yellow => Some(0xFFFF_D21F),
            Self::Blue => Some(0xFF20_80FF), Self::Red => Some(0xFFFF_3030),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkAssessment {
    pub chunk_x: i32, pub chunk_z: i32, pub score: u8, pub level: SuspicionLevel,
    pub observations: usize, pub base_detected: bool, pub farm_detected: bool,
    pub base_score: u8, pub farm_score: u8, pub reasons: Vec<&'static str>,
    pub families: Vec<EvidenceFamily>,
    pub natural_probability: u8,
    pub strong_trigger: bool,
}

impl ChunkAssessment {
    fn excluded(chunk_x: i32, chunk_z: i32) -> Self {
        Self { chunk_x, chunk_z, score: 0, level: SuspicionLevel::None, observations: 0,
            base_detected: false, farm_detected: false, base_score: 0, farm_score: 0,
            reasons: vec!["estrutura natural excluída"], families: Vec::new(), natural_probability: 100, strong_trigger: false }
    }
}

fn evidence_spec(kind: EvidenceKind, mode: RadarMode) -> Option<(EvidenceFamily, u8, bool)> {
    use EvidenceFamily::*;
    use EvidenceKind::*;
    let precise = mode == RadarMode::Precise;
    Some(match kind {
        Chest => (Storage, if precise { 2 } else { 3 }, false),
        TrappedChest => (Storage, if precise { 4 } else { 5 }, false),
        Barrel => (Storage, if precise { 5 } else { 7 }, false),
        EnderChest => (Storage, 5, false),
        ShulkerBox => (Storage, if precise { 12 } else { 14 }, true),
        Crafter => (RedstoneFarm, 10, true),
        Observer | Comparator | Dropper | Piston | StickyPiston | Repeater => (RedstoneFarm, 5, false),
        Dispenser => (RedstoneFarm, 3, false),
        Hopper => (RedstoneFarm, 3, false),
        Concrete => (Construction, if precise { 12 } else { 14 }, true),
        Glass | StainedGlass | Sign | HangingSign | Banner | ItemFrame | GlowItemFrame | RarePlanks | QuartzBlock | IronTrapdoor =>
            (Construction, if precise { 8 } else { 10 }, true),
        CommonPlanks => (Construction, if precise { 1 } else { 2 }, false),
        SkyBuild => (Construction, 6, false),
        TrialSpawner | Vault | TuffBricks | CopperBulb => return None,
        Torch | Lantern => (Lighting, 0, false),
        RedstoneTorch => (Lighting, 2, false),
        CraftingTable | EnchantingTable | Anvil | BrewingStand | Stonecutter | Workstation | Furnace | Smoker | BlastFurnace | Bed =>
            (Furniture, 3, false),
        AmethystCluster | AmethystSmallBud | AmethystMediumBud | AmethystLargeBud | BuddingAmethyst | Spawner =>
            (Furniture, 1, false),
        Chain | Carpet | Wool | Terracotta => (Construction, 2, false),
        ConstructionBlock => return None,
    })
}

fn is_storage(kind: EvidenceKind) -> bool {
    matches!(kind, EvidenceKind::Chest | EvidenceKind::TrappedChest | EvidenceKind::Barrel |
        EvidenceKind::EnderChest | EvidenceKind::ShulkerBox)
}

fn evidence_from(observations: &[BlockObservation], settings: &RadarSettings) -> Vec<Evidence> {
    observations.iter().filter_map(|b| {
        let (family, default_weight, strong) = evidence_spec(b.kind, settings.mode)?;
        let weight = settings.weights.get(&b.kind).copied().unwrap_or(default_weight);
        Some(Evidence { kind: b.kind, family, weight, position: [b.x, b.y, b.z], strong })
    }).collect()
}

/// Diminishing returns: each subsequent observation in a family contributes
/// progressively less. Weights and caps are initial estimates, not empirical
/// measurements; tune them with labelled real chunks.
fn family_score(items: &[Evidence], family: EvidenceFamily, cap: u8) -> u8 {
    let mut values: Vec<_> = items.iter().filter(|e| e.family == family).collect();
    values.sort_by_key(|e| (e.kind, e.position));
    let mut total = 0.0_f32;
    for (index, item) in values.iter().enumerate() {
        total += f32::from(item.weight) / (1.0 + index as f32 * 0.55);
    }
    total.round().min(f32::from(cap)) as u8
}

fn has_family(items: &[Evidence], family: EvidenceFamily) -> bool {
    items.iter().any(|e| e.family == family)
}

pub fn assess_chunk_with_settings(
    chunk_x: i32, chunk_z: i32, observations: &[BlockObservation],
    _activity: ActivitySignals, in_trial_chamber: bool,
    natural: NaturalContext, settings: &RadarSettings,
) -> ChunkAssessment {
    let mut unique = BTreeMap::new();
    let mut trial_pattern = in_trial_chamber;
    for b in observations {
        if b.x.div_euclid(16) == chunk_x && b.z.div_euclid(16) == chunk_z {
            unique.insert((b.x, b.y, b.z, b.kind), b.kind);
        }
    }
    let blocks: Vec<_> = unique.keys().map(|&(x,y,z,kind)| BlockObservation { x,y,z,kind }).collect();
    let marker_anchor = blocks.iter().any(|b| matches!(b.kind, EvidenceKind::TrialSpawner | EvidenceKind::Vault)
        && ((settings.trial_chamber_y_min - settings.trial_chamber_y_padding)..=(settings.trial_chamber_y_max + settings.trial_chamber_y_padding)).contains(&b.y));
    let tuff_count = blocks.iter().filter(|b| b.kind == EvidenceKind::TuffBricks).count();
    let bulb_count = blocks.iter().filter(|b| b.kind == EvidenceKind::CopperBulb).count();
    trial_pattern |= marker_anchor && tuff_count >= 8 && bulb_count >= 2;
    let evidence = evidence_from(&blocks, settings);
    let mut trigger_families = BTreeSet::new();
    let mut very_strong_trigger = false;
    for (kind, limit) in &settings.fast_limits {
        let count = blocks.iter().filter(|block| block.kind == *kind).count() as u16;
        if count >= (*limit).max(1) {
            if let Some((family, _, strong)) = evidence_spec(*kind, settings.mode) {
                trigger_families.insert(family);
                if *kind == EvidenceKind::Concrete || *kind == EvidenceKind::Crafter || *kind == EvidenceKind::ShulkerBox {
                    very_strong_trigger = true;
                }
                let _ = strong;
            }
        }
    }
    let storage_count = blocks.iter().filter(|b| is_storage(b.kind)).count();
    let has_storage = storage_count > 0;
    let mut reasons = Vec::new();

    let mut family_scores = BTreeMap::new();
    for family in [EvidenceFamily::Storage, EvidenceFamily::RedstoneFarm, EvidenceFamily::Construction,
        EvidenceFamily::Lighting, EvidenceFamily::Furniture] {
        let cap = settings.family_caps.get(&family).copied().unwrap_or(settings.family_cap);
        let mut score = family_score(&evidence, family, cap);
        // Hoppers are only useful when a storage signal is already present.
        if family == EvidenceFamily::RedstoneFarm && !has_storage {
            let hoppers = evidence.iter().filter(|e| e.family == family && e.kind == EvidenceKind::Hopper).count();
            if hoppers > 0 { score = score.saturating_sub((hoppers.min(4) * 3) as u8); }
        }
        if score > 0 { family_scores.insert(family, score); }
    }

    let mut raw = family_scores.values().copied().map(u16::from).sum::<u16>().min(100) as u8;
    let natural_probability = natural.structure_probability.min(100);
    let trial_probability = natural.trial_chamber_probability.max(if trial_pattern { 85 } else { 0 }).min(100);
    let has_player_evidence = blocks.iter().any(|b| matches!(b.kind, EvidenceKind::Concrete | EvidenceKind::ShulkerBox
        | EvidenceKind::TrappedChest | EvidenceKind::RarePlanks | EvidenceKind::Crafter)) || storage_count >= 4;
    // Natural-structure confidence suppresses weak evidence while retaining
    // player-specific evidence for scoring and classification.
    let penalty = match settings.mode {
        RadarMode::Precise => natural_probability,
        RadarMode::Sensitive => natural_probability.saturating_mul(65) / 100,
    };
    raw = ((u16::from(raw) * u16::from(100 - penalty)) / 100) as u8;
    if natural_probability >= 80 && !has_player_evidence {
        raw = 0;
        family_scores.clear();
    }
    if trial_probability > 0 {
        if has_player_evidence {
            raw = ((u16::from(raw) * u16::from(100 - trial_probability.min(75))) / 100) as u8;
        } else {
            raw = 0;
            family_scores.clear();
        }
    }

    let families: Vec<_> = family_scores.keys().copied().collect();
    let strong_trigger = very_strong_trigger && families.len() >= 2;
    let level = if families.len() >= 3 { SuspicionLevel::Red }
        else if families.len() >= 2 { SuspicionLevel::Blue }
        else if (!families.is_empty() && raw >= settings.yellow_threshold) || !trigger_families.is_empty() { SuspicionLevel::Yellow }
        else { SuspicionLevel::None };

    for family in &families { reasons.push(family.label()); }
    if natural_probability > 0 { reasons.push("penalidade de estrutura natural"); }

    let storage_score = family_scores.get(&EvidenceFamily::Storage).copied().unwrap_or(0);
    let farm_score = family_scores.get(&EvidenceFamily::RedstoneFarm).copied().unwrap_or(0);
    let base_detected = storage_score > 0 || family_scores.contains_key(&EvidenceFamily::Construction);
    let farm_detected = farm_score > 0;
    let _ = strong_families;

    ChunkAssessment { chunk_x, chunk_z, score: raw, level, observations: blocks.len(),
        base_detected, farm_detected, base_score: storage_score, farm_score,
        reasons, families, natural_probability, strong_trigger }
}

/// Compatibility wrapper for existing callers.
pub fn assess_chunk(chunk_x: i32, chunk_z: i32, observations: &[BlockObservation],
    activity: ActivitySignals, in_trial_chamber: bool) -> ChunkAssessment {
    assess_chunk_with_settings(chunk_x, chunk_z, observations, activity, in_trial_chamber,
        NaturalContext::default(), &RadarSettings::default())
}

/// Stateful hysteresis. A promotion needs N consecutive scans; demotion only
/// occurs when the score falls below the current level by the configured margin.
#[derive(Default)]
pub struct RadarTracker { states: BTreeMap<(i32, i32), TrackState> }

#[derive(Clone, Copy, Default)]
struct TrackState {
    level: Option<SuspicionLevel>,
    candidate: Option<SuspicionLevel>,
    streak: u8,
    strong_streak: u8,
}

impl RadarTracker {
    pub fn apply(&mut self, assessment: &mut ChunkAssessment, settings: &RadarSettings) {
        let key = (assessment.chunk_x, assessment.chunk_z);
        let state = self.states.entry(key).or_default();
        let mut desired = assessment.level;
        if assessment.strong_trigger {
            state.strong_streak = state.strong_streak.saturating_add(1);
            if state.strong_streak >= settings.promote_scans.max(1) {
                state.level = Some(SuspicionLevel::Red);
                state.candidate = None;
                state.streak = 0;
                desired = SuspicionLevel::Red;
            }
        } else {
            state.strong_streak = 0;
        }
        let current = state.level.unwrap_or(SuspicionLevel::None);
        let rank = |level| match level { SuspicionLevel::None => 0, SuspicionLevel::Yellow => 1,
            SuspicionLevel::Blue => 2, SuspicionLevel::Red => 3 };
        let threshold = match current { SuspicionLevel::None => 0, SuspicionLevel::Yellow => settings.yellow_threshold,
            SuspicionLevel::Blue => settings.blue_threshold, SuspicionLevel::Red => settings.red_threshold };
        if rank(desired) > rank(current) {
            if state.candidate == Some(desired) { state.streak = state.streak.saturating_add(1); }
            else { state.candidate = Some(desired); state.streak = 1; }
            if state.streak >= settings.promote_scans.max(1) { state.level = Some(desired); state.candidate = None; state.streak = 0; }
        } else if rank(desired) < rank(current) {
            if assessment.score.saturating_add(settings.demote_margin) < threshold {
                state.level = Some(desired); state.candidate = None; state.streak = 0;
            }
        } else { state.candidate = None; state.streak = 0; if state.level.is_none() { state.level = Some(desired); } }
        assessment.level = state.level.unwrap_or(SuspicionLevel::None);
    }
}

pub fn assess_loaded_observations(observations: &[BlockObservation], trial_chambers: &BTreeSet<(i32,i32)>) -> Vec<ChunkAssessment> {
    assess_loaded_observations_with_settings(observations, trial_chambers, &RadarSettings::default())
}

pub fn assess_loaded_observations_with_settings(
    observations: &[BlockObservation], trial_chambers: &BTreeSet<(i32,i32)>, settings: &RadarSettings,
) -> Vec<ChunkAssessment> {
    assess_loaded_observations_with_contexts(observations, trial_chambers, &BTreeMap::new(), settings)
}

pub fn assess_loaded_observations_with_contexts(
    observations: &[BlockObservation], trial_chambers: &BTreeSet<(i32,i32)>,
    natural_contexts: &BTreeMap<(i32,i32), NaturalContext>, settings: &RadarSettings,
) -> Vec<ChunkAssessment> {
    let mut chunks = BTreeMap::<(i32,i32), Vec<BlockObservation>>::new();
    for b in observations { chunks.entry((b.x.div_euclid(16), b.z.div_euclid(16))).or_default().push(*b); }
    let mut results: Vec<_> = chunks.into_iter().map(|((cx,cz), blocks)|
        assess_chunk_with_settings(cx,cz,&blocks,ActivitySignals::default(),trial_chambers.contains(&(cx,cz)),
            natural_contexts.get(&(cx,cz)).copied().unwrap_or_default(),settings)).collect();
    let snapshot = results.clone();
    for result in &mut results {
        let neighbors: Vec<_> = snapshot.iter().filter(|other| {
            let dx = (other.chunk_x - result.chunk_x).abs();
            let dz = (other.chunk_z - result.chunk_z).abs();
            (dx != 0 || dz != 0) && dx <= 1 && dz <= 1
        }).collect();
        if !neighbors.is_empty() {
            let best = neighbors.iter().map(|n| n.score).max().unwrap_or(0);
            let neighbor_bonus = ((u16::from(best) * u16::from(settings.neighbor_weight_percent)) / 100) as u8;
            result.score = result.score.saturating_add(neighbor_bonus).min(100);
            let mut combined: BTreeSet<EvidenceFamily> = result.families.iter().copied().collect();
            for neighbor in &neighbors {
                combined.extend(neighbor.families.iter().copied());
            }
            result.families = combined.into_iter().collect();
            if result.families.len() >= 3 { result.level = SuspicionLevel::Red; }
            else if result.families.len() >= 2 && result.level == SuspicionLevel::Yellow {
                result.level = SuspicionLevel::Blue;
            }
        }
    }
    results
}


/// Export current assessments for offline calibration. The caller chooses where to
/// persist this text; the radar never writes to a server or scans unloaded chunks.
pub fn assessments_csv(items: &[ChunkAssessment]) -> String {
    let mut out = String::from("chunk_x,chunk_z,score,level,observations,natural_probability,families,reasons\n");
    for item in items {
        let level = match item.level { SuspicionLevel::None => "gray", SuspicionLevel::Yellow => "yellow",
            SuspicionLevel::Blue => "blue", SuspicionLevel::Red => "red" };
        let families = item.families.iter().map(|f| f.label()).collect::<Vec<_>>().join("|");
        let reasons = item.reasons.join("|");
        out.push_str(&format!("{},{},{},{},{},{},\"{}\",\"{}\"\n",
            item.chunk_x, item.chunk_z, item.score, level, item.observations,
            item.natural_probability, families.replace('"', "\"\""), reasons.replace('"', "\"\"")));
    }
    out
}

pub fn assessments_json(items: &[ChunkAssessment]) -> String {
    let mut out = String::from("[");
    for (index, item) in items.iter().enumerate() {
        if index > 0 { out.push(','); }
        let level = match item.level { SuspicionLevel::None => "gray", SuspicionLevel::Yellow => "yellow",
            SuspicionLevel::Blue => "blue", SuspicionLevel::Red => "red" };
        let families = item.families.iter().map(|f| format!("\"{}\"", f.label())).collect::<Vec<_>>().join(",");
        out.push_str(&format!("{{\"chunk_x\":{},\"chunk_z\":{},\"score\":{},\"level\":\"{}\",\"observations\":{},\"natural_probability\":{},\"families\":[{}]}}",
            item.chunk_x, item.chunk_z, item.score, level, item.observations, item.natural_probability, families));
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(x:i32, z:i32, kind:EvidenceKind)->BlockObservation { BlockObservation{x,y:40,z,kind} }

    #[test] fn fifty_chests_alone_never_become_red() {
        let blocks:Vec<_>=(0..50).map(|i| b(i % 16, i / 16, EvidenceKind::Chest)).collect();
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::Yellow);
    }
    #[test] fn mixed_base_evidence_can_be_red() {
        let mut blocks:Vec<_>=(0..8).map(|x| b(x,1,EvidenceKind::Chest)).collect();
        blocks.extend([b(9,1,EvidenceKind::Concrete),b(10,1,EvidenceKind::Sign),b(11,1,EvidenceKind::Crafter)]);
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::Red);
    }
    #[test] fn hopper_without_storage_is_weak() {
        let blocks=vec![b(1,1,EvidenceKind::Hopper)];
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::None);
    }
    #[test] fn trial_chamber_without_player_evidence_is_suppressed() {
        let a=assess_chunk(0,0,&[b(1,1,EvidenceKind::Barrel)],ActivitySignals::default(),true);
        assert_eq!(a.level,SuspicionLevel::None);
    }
    #[test] fn natural_context_uses_dimension_biome_and_height_hints() {
        let ordinary = estimate_natural_context(DimensionHint::Overworld, "minecraft:plains", 80, false);
        let underground = estimate_natural_context(DimensionHint::Overworld, "minecraft:desert", -20, false);
        let nether = estimate_natural_context(DimensionHint::Nether, "minecraft:basalt_deltas", 60, false);
        assert!(ordinary.structure_probability < underground.structure_probability);
        assert!(nether.structure_probability > ordinary.structure_probability);
        assert_eq!(estimate_natural_context(DimensionHint::Overworld, "minecraft:plains", 80, true).structure_probability, 100);
    }
    #[test] fn natural_context_reduces_score() {
        let blocks=vec![b(1,1,EvidenceKind::ShulkerBox),b(2,1,EvidenceKind::Crafter)];
        let clear=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        let natural=assess_chunk_with_settings(0,0,&blocks,ActivitySignals::default(),false,
            NaturalContext{structure_probability:80, ..NaturalContext::default()},&RadarSettings::default());
        assert!(natural.score < clear.score);
    }
    #[test] fn village_like_natural_context_is_suppressed() {
        let blocks=vec![b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::Bed),
            b(3,1,EvidenceKind::Torch),b(4,1,EvidenceKind::CraftingTable)];
        let a=assess_chunk_with_settings(0,0,&blocks,ActivitySignals::default(),false,
            NaturalContext{structure_probability:95, ..NaturalContext::default()},&RadarSettings::default());
        assert!(a.score < 10);
    }
    #[test] fn abandoned_mineshaft_context_is_suppressed() {
        let blocks=vec![b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::Torch),
            b(3,1,EvidenceKind::Spawner),b(4,1,EvidenceKind::Barrel)];
        let a=assess_chunk_with_settings(0,0,&blocks,ActivitySignals::default(),false,
            NaturalContext{structure_probability:95, ..NaturalContext::default()},&RadarSettings::default());
        assert!(a.score < 10);
    }
    #[test] fn small_base_with_storage_and_construction_is_blue() {
        let blocks=vec![b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::Chest),
            b(3,1,EvidenceKind::Chest),b(4,1,EvidenceKind::Chest),
            b(5,1,EvidenceKind::Concrete),b(6,1,EvidenceKind::Sign)];
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::Blue);
    }
    #[test] fn split_base_uses_neighbor_families() {
        let mut blocks=vec![b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::Chest),
            b(3,1,EvidenceKind::Chest),b(4,1,EvidenceKind::Chest),
            b(5,1,EvidenceKind::Concrete),b(6,1,EvidenceKind::Sign)];
        blocks.extend([b(16,1,EvidenceKind::Crafter),b(17,1,EvidenceKind::Observer)]);
        let assessed=assess_loaded_observations(&blocks,&BTreeSet::new());
        assert!(assessed.iter().any(|a| a.level == SuspicionLevel::Red));
    }
    #[test] fn common_planks_are_weak_and_rare_planks_trigger_at_one() {
        let common = assess_chunk(0,0,&[b(1,1,EvidenceKind::CommonPlanks)],ActivitySignals::default(),false);
        let rare = assess_chunk(0,0,&[b(1,1,EvidenceKind::RarePlanks)],ActivitySignals::default(),false);
        assert_eq!(common.level,SuspicionLevel::None);
        assert_eq!(rare.level,SuspicionLevel::Yellow);
    }
    #[test] fn two_families_are_blue_even_when_score_is_low() {
        let a=assess_chunk(0,0,&[b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::CommonPlanks)],ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::Blue);
    }
    #[test] fn two_families_and_confirmed_strong_trigger_become_red() {
        let settings=RadarSettings{promote_scans:3,..RadarSettings::default()};
        let mut tracker=RadarTracker::default();
        let blocks=[b(1,1,EvidenceKind::Chest),b(2,1,EvidenceKind::Concrete)];
        for scan in 0..3 {
            let mut a=assess_chunk_with_settings(0,0,&blocks,ActivitySignals::default(),false,NaturalContext::default(),&settings);
            tracker.apply(&mut a,&settings);
            assert_eq!(a.level,if scan==2 { SuspicionLevel::Red } else { SuspicionLevel::None });
        }
    }
    #[test] fn trial_chamber_penalty_keeps_clear_player_evidence() {
        let blocks=[b(1,1,EvidenceKind::ShulkerBox),b(2,1,EvidenceKind::Concrete)];
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),true);
        assert_eq!(a.level,SuspicionLevel::Blue);
        assert!(a.score < assess_chunk(0,0,&blocks,ActivitySignals::default(),false).score);
    }
    #[test] fn sky_height_reference_ignores_leaves_and_ice() {
        assert!(is_natural_ground_block("minecraft:stone"));
        assert!(is_natural_ground_block("minecraft:grass_block"));
        assert!(!is_natural_ground_block("minecraft:oak_leaves"));
        assert!(!is_natural_ground_block("minecraft:ice"));
        assert!(!is_natural_ground_block("minecraft:packed_ice"));
        let settings=RadarSettings::default();
        assert!(is_above_natural_surface(45,40,&settings));
        assert!(!is_above_natural_surface(43,40,&settings));
        assert!(!is_above_natural_surface(200,40,&settings));
    }
    #[test] fn trial_marker_cluster_suppresses_and_crafter_is_not_a_marker() {
        let mut markers=vec![BlockObservation{x:1,y:-30,z:1,kind:EvidenceKind::TrialSpawner}];
        markers.extend((0..8).map(|i| BlockObservation{x:2+i,y:-30,z:1,kind:EvidenceKind::TuffBricks}));
        markers.extend([BlockObservation{x:3,y:-29,z:2,kind:EvidenceKind::CopperBulb},
            BlockObservation{x:4,y:-29,z:2,kind:EvidenceKind::CopperBulb},
            BlockObservation{x:5,y:-29,z:2,kind:EvidenceKind::Crafter}]);
        let trial=assess_chunk(0,0,&markers,ActivitySignals::default(),false);
        let plain_crafter=assess_chunk(0,0,&[b(1,1,EvidenceKind::Crafter)],ActivitySignals::default(),false);
        assert!(trial.score < plain_crafter.score);
        assert_eq!(trial.level,SuspicionLevel::Yellow);
        assert_eq!(plain_crafter.level,SuspicionLevel::Yellow);
    }
    #[test] fn sky_build_is_construction_evidence() {
        let a=assess_chunk(0,0,&[b(1,1,EvidenceKind::SkyBuild)],ActivitySignals::default(),false);
        assert_eq!(a.families,vec![EvidenceFamily::Construction]);
    }
    #[test] fn isolated_redstone_farm_is_yellow() {
        let blocks=vec![b(1,1,EvidenceKind::Crafter),b(2,1,EvidenceKind::Observer),
            b(3,1,EvidenceKind::Repeater),b(4,1,EvidenceKind::Piston)];
        let a=assess_chunk(0,0,&blocks,ActivitySignals::default(),false);
        assert_eq!(a.level,SuspicionLevel::Yellow);
    }
    #[test] fn tracker_requires_repeated_promotions() {
        let settings=RadarSettings{promote_scans:3,..RadarSettings::default()};
        let mut tracker=RadarTracker::default();
        let mut a=assess_chunk(0,0,&[b(1,1,EvidenceKind::ShulkerBox)],ActivitySignals::default(),false);
        tracker.apply(&mut a,&settings); assert_eq!(a.level,SuspicionLevel::None);
        let mut a=assess_chunk(0,0,&[b(1,1,EvidenceKind::ShulkerBox)],ActivitySignals::default(),false);
        tracker.apply(&mut a,&settings); assert_eq!(a.level,SuspicionLevel::None);
        let mut a=assess_chunk(0,0,&[b(1,1,EvidenceKind::ShulkerBox)],ActivitySignals::default(),false);
        tracker.apply(&mut a,&settings); assert_eq!(a.level,SuspicionLevel::Yellow);
    }
}
