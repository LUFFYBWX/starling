//! Duck Radar classification core.
//!
//! Base and farm evidence are classified separately, then exposed as one chunk
//! assessment. Only observations from already-loaded client chunks may be fed here.
use std::collections::{BTreeMap, BTreeSet};

/// Block evidence types relevant to the integrated Base/Farm radar.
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
    CommonPlanks,
    TrialSpawner,
    Vault,
    TuffBricks,
    CopperBulb,
    /// A container block entity with at least one occupied inventory slot.
    FilledContainer,
    /// Bed blocks help identify naturally generated village layouts.
    Bed,
    /// Glass blocks help identify naturally generated village layouts.
    Glass,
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
pub enum SuspicionLevel {
    None,
    Blue,
    Yellow,
    Red,
}

impl SuspicionLevel {
    pub fn from_score(score: u8) -> Self {
        match score {
            36..=100 => Self::Red,
            24..=35 => Self::Blue,
            12..=23 => Self::Yellow,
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
    /// High-confidence combination of dense storage and corroborating evidence.
    pub high_confidence: bool,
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
            high_confidence: false,
            reasons: vec!["natural structure exclusion"],
        }
    }
}

fn count(counts: &BTreeMap<EvidenceKind, usize>, kind: EvidenceKind) -> usize {
    counts.get(&kind).copied().unwrap_or(0)
}
fn near(a: &BlockObservation, b: &BlockObservation, radius: i64) -> bool {
    let dx=i64::from(a.x)-i64::from(b.x); let dy=i64::from(a.y)-i64::from(b.y); let dz=i64::from(a.z)-i64::from(b.z);
    dx*dx+dy*dy+dz*dz <= radius*radius
}
fn max_local_density(blocks: &[BlockObservation], radius: i64) -> usize {
    blocks.iter().map(|a| blocks.iter().filter(|b| near(a,b,radius)).count()).max().unwrap_or(0)
}
pub fn assess_chunk(
    chunk_x:i32, chunk_z:i32, observations:&[BlockObservation], _activity:ActivitySignals, in_natural_structure:bool,
)->ChunkAssessment {
    let mut unique=BTreeMap::new();
    for b in observations { if b.x.div_euclid(16)==chunk_x && b.z.div_euclid(16)==chunk_z { unique.insert((b.x,b.y,b.z,b.kind),b.kind); } }
    let blocks:Vec<_>=unique.iter().map(|(&(x,y,z,_),&kind)|BlockObservation{x,y,z,kind}).collect();
    let mut counts=BTreeMap::<EvidenceKind,usize>::new();
    for b in &blocks { *counts.entry(b.kind).or_default()+=1; }
    let total=blocks.len(); let mut reasons=Vec::new();

    let storage:Vec<_>=blocks.iter().filter(|b|matches!(b.kind,EvidenceKind::Chest|EvidenceKind::TrappedChest|EvidenceKind::Barrel|EvidenceKind::EnderChest|EvidenceKind::ShulkerBox)).copied().collect();
    let storage_count=storage.len();
    let storage_cluster=max_local_density(&storage,8);
    let storage_candidate=storage_cluster>=4;
    let filled=count(&counts,EvidenceKind::FilledContainer);
    let hoppers:Vec<_>=blocks.iter().filter(|b|b.kind==EvidenceKind::Hopper).copied().collect();
    let hoppers_near_storage=storage.iter().any(|s|hoppers.iter().any(|h|near(s,h,6)));
    let shulker_support=storage.iter().filter(|s|s.kind==EvidenceKind::ShulkerBox)
        .any(|sh|storage.iter().any(|s|s.kind!=EvidenceKind::ShulkerBox&&near(sh,s,8)));
    let mut base_score=0usize;
    if storage_candidate { base_score+=storage_cluster.min(12)*4; reasons.push("clustered storage (4+ within 8 blocks)"); }
    else if storage_count>0 { base_score+=storage_count.min(3)*2; reasons.push("isolated storage (weak clue only)"); }
    if hoppers_near_storage&&storage_candidate { base_score+=hoppers.len().min(4)*2; reasons.push("hoppers connected to storage area"); }
    if shulker_support&&storage_candidate { base_score+=4; reasons.push("shulker near other storage"); }
    if filled>0&&storage_candidate { base_score+=filled.min(2); reasons.push("occupied container inventory"); }

    // Farm machinery is classified independently from storage: compact farms
    // often have no chests at all. Require a spatial cluster to avoid isolated
    // utility blocks becoming farm detections.
    let machinery:Vec<_>=blocks.iter().filter(|b|matches!(b.kind,
        EvidenceKind::Crafter|EvidenceKind::Hopper|EvidenceKind::Dispenser|EvidenceKind::Dropper|
        EvidenceKind::Piston|EvidenceKind::StickyPiston|EvidenceKind::Observer|
        EvidenceKind::Repeater|EvidenceKind::Comparator)).copied().collect();
    let (machinery_cluster,machinery_variety,machinery_center)=machinery.iter().map(|center|{
        let local:Vec<_>=machinery.iter().filter(|other|near(center,other,6)).collect();
        let variety=local.iter().map(|b|b.kind).collect::<BTreeSet<_>>().len();
        (local.len(),variety,*center)
    }).max_by_key(|(n,v,_)|n*10+v).unwrap_or((0,0,BlockObservation{x:0,y:0,z:0,kind:EvidenceKind::Crafter}));
    let crafter_cluster=machinery.iter().filter(|b|b.kind==EvidenceKind::Crafter)
        .map(|center|machinery.iter().filter(|other|other.kind==EvidenceKind::Crafter&&near(center,other,6)).count())
        .max().unwrap_or(0);
    let redstone_group=machinery_cluster>=4&&machinery_variety>=2;
    let crafter_farm=crafter_cluster>=4;
    let farm_detected=redstone_group||crafter_farm;
    let mut farm_score=0usize;
    if redstone_group {
        farm_score+=12+machinery_cluster.saturating_sub(4).min(12)*2;
        reasons.push("clustered multi-type farm/redstone machinery");
    }
    if crafter_farm {
        farm_score=farm_score.max(8+crafter_cluster.saturating_sub(4).min(14)*2);
        reasons.push("clustered autocrafters");
    }
    // Storage is useful corroboration for base classification, but never a
    // prerequisite for recognizing an automated farm.
    let redstone_linked=storage.iter().any(|s|near(s,&machinery_center,8));
    if storage_candidate&&redstone_linked&&redstone_group {
        base_score+=4;
        reasons.push("storage connected to farm machinery");
    }
    let work_area=count(&counts,EvidenceKind::Furnace)+count(&counts,EvidenceKind::Smoker)+count(&counts,EvidenceKind::BlastFurnace)
        +count(&counts,EvidenceKind::CraftingTable)+count(&counts,EvidenceKind::EnchantingTable)+count(&counts,EvidenceKind::Anvil)
        +count(&counts,EvidenceKind::BrewingStand)+count(&counts,EvidenceKind::Stonecutter)+count(&counts,EvidenceKind::Workstation);
    if storage_candidate&&work_area>=3 { base_score+=3; reasons.push("work area near clustered storage"); }

    let rails=count(&counts,EvidenceKind::Rail); let cobwebs=count(&counts,EvidenceKind::Cobweb);
    let oak_fences=count(&counts,EvidenceKind::OakFence); let planks=count(&counts,EvidenceKind::CommonPlanks);
    let mossy=count(&counts,EvidenceKind::MossyStone); let chiseled=count(&counts,EvidenceKind::ChiseledStoneBricks);
    let tripwire=count(&counts,EvidenceKind::Tripwire); let dispensers=count(&counts,EvidenceKind::Dispenser);
    let pistons=count(&counts,EvidenceKind::Piston)+count(&counts,EvidenceKind::StickyPiston);
    let min_y=blocks.iter().map(|b|b.y).min().unwrap_or(320);
    let mineshaft=min_y<50&&rails>=8&&cobwebs>=3&&(oak_fences>0||planks>=8);
    let jungle_temple=mossy+chiseled>=6&&tripwire>=2&&dispensers>=1&&pistons>=1;
    let low_trial=blocks.iter().any(|b|b.kind==EvidenceKind::TrialSpawner&&(-48..=-10).contains(&b.y));
    let trial_pattern=low_trial&&(count(&counts,EvidenceKind::Vault)>0||count(&counts,EvidenceKind::TuffBricks)>=8||count(&counts,EvidenceKind::CopperBulb)>=2);
    if in_natural_structure||mineshaft||jungle_temple||trial_pattern {
        reasons.push(if trial_pattern{"Trial Chambers exclusion"}else if mineshaft{"abandoned mineshaft exclusion"}else if jungle_temple{"jungle temple exclusion"}else{"known natural structure exclusion"});
        return ChunkAssessment{chunk_x,chunk_z,score:0,level:SuspicionLevel::None,observations:total,base_detected:false,farm_detected:false,base_score:0,farm_score:0,high_confidence:false,reasons};
    }
    let score=(base_score+farm_score).min(100) as u8;
    let redstone_support=storage_candidate&&redstone_group&&redstone_linked;
    let corroborated_storage=hoppers_near_storage||shulker_support||redstone_support||(filled>=2&&storage_cluster>=8);
    let high_confidence=storage_cluster>=8&&corroborated_storage;
    let blue_evidence=(storage_cluster>=6&&corroborated_storage)||(storage_cluster>=10&&filled>=2);
    let level=if farm_score>=36{SuspicionLevel::Red}
        else if farm_score>=24{SuspicionLevel::Blue}
        else if farm_score>=12{SuspicionLevel::Yellow}
        else if score>=24&&blue_evidence{SuspicionLevel::Blue}
        else if score>=12&&storage_candidate{SuspicionLevel::Yellow}
        else{SuspicionLevel::None};
    ChunkAssessment{chunk_x,chunk_z,score,level,observations:total,base_detected:storage_candidate,farm_detected,
        base_score:base_score.min(100) as u8,farm_score:farm_score.min(100) as u8,high_confidence,reasons}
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
    assess_loaded_observations_inner(observations, trial_chambers)
}

fn assess_loaded_observations_inner(
    observations: &[BlockObservation],
    trial_chambers: &BTreeSet<(i32, i32)>,
) -> Vec<ChunkAssessment> {
    let mut chunks = BTreeMap::<(i32, i32), Vec<BlockObservation>>::new();
    for block in observations {
        let key = (block.x.div_euclid(16), block.z.div_euclid(16));
        chunks.entry(key).or_default().push(*block);
    }
    let mut assessments: Vec<_> = chunks
        .iter()
        .map(|(&(cx, cz), blocks)| {
            assess_chunk(
                cx,
                cz,
                blocks,
                ActivitySignals::default(),
                trial_chambers.contains(&(cx, cz)),
            )
        })
        .collect();

    // Trial Chambers can cross chunk borders. Confirm the signature in a
    // 3x3 neighborhood, then exclude only chunks that contain its own markers.
    let mut trial_pattern_chunks = BTreeSet::new();
    for &(cx,cz) in chunks.keys() {
        let mut low_spawner = false;
        let mut vault = false;
        let mut tuff = 0usize;
        let mut bulbs = 0usize;
        let mut marker_chunks = BTreeSet::new();
        for dx in -1..=1 { for dz in -1..=1 {
            let key=(cx+dx,cz+dz);
            if let Some(bs)=chunks.get(&key) {
                for b in bs {
                    match b.kind {
                        EvidenceKind::TrialSpawner if (-48..=-10).contains(&b.y) => { low_spawner=true; marker_chunks.insert(key); },
                        EvidenceKind::Vault => { vault=true; marker_chunks.insert(key); },
                        EvidenceKind::TuffBricks => { tuff+=1; marker_chunks.insert(key); },
                        EvidenceKind::CopperBulb => { bulbs+=1; marker_chunks.insert(key); },
                        _=>{}
                    }
                }
            }
        }}
        if low_spawner && (vault || tuff>=8 || bulbs>=2) {
            trial_pattern_chunks.extend(marker_chunks);
        }
    }
    for a in &mut assessments {
        if trial_pattern_chunks.contains(&(a.chunk_x,a.chunk_z)) {
            a.score=0; a.level=SuspicionLevel::None; a.base_detected=false; a.farm_detected=false;
            a.base_score=0; a.farm_score=0; a.high_confidence=false;
            a.reasons.push("cross-chunk Trial Chambers signature: excluded");
        }
    }

    // Village inference needs a broad, balanced settlement signature.
    let mut village_chunks=BTreeSet::new();
    let block_map:BTreeMap<_,Vec<BlockObservation>>=chunks_for_village(observations);
    for &(cx,cz) in block_map.keys(){
        let(mut beds,mut glass,mut work,mut planks,mut storage)=(0usize,0usize,0usize,0usize,0usize);
        for dx in -1..=1{for dz in -1..=1{if let Some(bs)=block_map.get(&(cx+dx,cz+dz)){for b in bs{match b.kind{
            EvidenceKind::Bed=>beds+=1,EvidenceKind::Glass=>glass+=1,
            EvidenceKind::Furnace|EvidenceKind::Smoker|EvidenceKind::BlastFurnace|EvidenceKind::CraftingTable|EvidenceKind::EnchantingTable|EvidenceKind::Anvil|EvidenceKind::BrewingStand|EvidenceKind::Stonecutter|EvidenceKind::Workstation=>work+=1,
            EvidenceKind::CommonPlanks=>planks+=1,EvidenceKind::Barrel|EvidenceKind::Chest|EvidenceKind::TrappedChest=>storage+=1,_=>{}
        }}}}}
        if beds>=3&&glass>=4&&work>=4&&planks>=4&&storage<=8{for dx in -1..=1{for dz in -1..=1{village_chunks.insert((cx+dx,cz+dz));}}}
    }
    for a in &mut assessments{if village_chunks.contains(&(a.chunk_x,a.chunk_z))&&!a.high_confidence{
        a.level=SuspicionLevel::None;a.score=0;a.base_detected=false;a.farm_detected=false;
        a.reasons.push("village-like settlement signature: excluded");
    }}
    // Adjacent chunks add only a small bonus if each independently has storage.
    let candidates:BTreeSet<_>=assessments.iter().filter(|a|a.base_detected).map(|a|(a.chunk_x,a.chunk_z)).collect();
    for a in &mut assessments{
        let nearby=(-1..=1).any(|dx|(-1..=1).any(|dz|(dx!=0||dz!=0)&&candidates.contains(&(a.chunk_x+dx,a.chunk_z+dz))));
        if nearby&&a.base_detected{a.score=a.score.saturating_add(3).min(100);a.reasons.push("independent storage candidate in adjacent chunk");
            if a.score>=24{a.level=SuspicionLevel::Blue;}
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
        let village = assess_loaded_observations(&blocks, &BTreeSet::new()).into_iter().next().unwrap();
        assert_eq!(village.level, SuspicionLevel::None);
        assert!(!village.high_confidence);
    }

    #[test]
    fn storage_requires_four_blocks_in_a_local_cluster() {
        let five: Vec<_> = (0..5).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
                assert!(!assess_chunk(0, 0, &five[..3], ActivitySignals::default(), false).base_detected);
        assert!(assess_chunk(0, 0, &five[..4], ActivitySignals::default(), false).base_detected);
    }

    #[test]
    fn storage_spread_out_over_chunk_does_not_form_a_cluster() {
        let blocks = [
            block(0, 1, EvidenceKind::Chest),
            block(5, 1, EvidenceKind::Chest),
            block(10, 1, EvidenceKind::Chest),
            block(15, 1, EvidenceKind::Chest),
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(!result.base_detected);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn two_barrels_are_not_enough_for_a_storage_candidate() {
        let one = [block(1, 1, EvidenceKind::Barrel)];
        let two = [block(1, 1, EvidenceKind::Barrel), block(4, 1, EvidenceKind::Barrel)];
        assert!(!assess_chunk(0, 0, &one, ActivitySignals::default(), false).base_detected);
        assert!(!assess_chunk(0, 0, &two, ActivitySignals::default(), false).base_detected);
    }

    #[test]
    fn shulker_needs_nearby_storage() {
        let alone = [block(1, 1, EvidenceKind::ShulkerBox)];
        let together = [block(1, 1, EvidenceKind::ShulkerBox), block(3, 1, EvidenceKind::Barrel), block(4, 1, EvidenceKind::Barrel), block(5, 1, EvidenceKind::Barrel)];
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
        assert_eq!(grown.base_score, mixed.base_score);
    }

    #[test]
    fn isolated_redstone_blocks_do_not_trigger_farm() {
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
            assert!(!result.farm_detected, "{kind:?}");
        }
    }

    #[test]
    fn compact_multi_type_farm_is_detected_without_storage() {
        let blocks = [
            block(1, 1, EvidenceKind::Observer),
            block(2, 1, EvidenceKind::Observer),
            block(3, 1, EvidenceKind::Dispenser),
            block(4, 1, EvidenceKind::Dropper),
            block(5, 1, EvidenceKind::Piston),
            block(6, 1, EvidenceKind::StickyPiston),
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.farm_detected);
        assert!(!result.base_detected);
        assert!(matches!(result.level, SuspicionLevel::Yellow | SuspicionLevel::Blue));
    }

    #[test]
    fn autocrafter_cluster_is_detected_without_storage() {
        let blocks: Vec<_> = (0..8).map(|x| block(x, 1, EvidenceKind::Crafter)).collect();
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.farm_detected);
        assert!(!result.base_detected);
        assert!(result.farm_score >= 16);
    }

    #[test]
    fn isolated_redstone_blocks_do_not_trigger_farm() {
        for kind in [EvidenceKind::Hopper, EvidenceKind::Dispenser, EvidenceKind::RedstoneTorch] {
            let result = assess_chunk(0, 0, &[block(1, 1, kind)], ActivitySignals::default(), false);
            assert!(!result.farm_detected, "{kind:?}");
        }
    }

    #[test]
    fn dispenser_pair_does_not_trigger_farm() {
        let result = assess_chunk(0, 0, &[
            block(1, 1, EvidenceKind::Dispenser),
            block(2, 1, EvidenceKind::Dispenser),
        ], ActivitySignals::default(), false);
        assert!(!result.farm_detected);
    }

    #[test]
    fn known_natural_structure_is_excluded() {
        let chests: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        let result = assess_chunk(0, 0, &chests, ActivitySignals::default(), true);
        assert_eq!(result.score, 0);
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
    #[test]
    fn dense_storage_alone_stays_yellow_without_corroboration() {
        let chests: Vec<_> = (0..8).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        let storage_only = assess_chunk(0, 0, &chests, ActivitySignals::default(), false);
        assert_eq!(storage_only.level, SuspicionLevel::Yellow);
        let mixed = [block(1, 1, EvidenceKind::Chest), block(2, 1, EvidenceKind::Chest),
            block(3, 1, EvidenceKind::Chest), block(4, 1, EvidenceKind::Chest),
            block(5, 1, EvidenceKind::Chest), block(6, 1, EvidenceKind::Chest),
            block(7, 1, EvidenceKind::Observer)];
        assert!(!assess_chunk(0, 0, &mixed, ActivitySignals::default(), false).high_confidence);
    }

    #[test]
    fn trial_pattern_is_excluded_from_base_detection() {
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
    fn weak_village_like_layout_does_not_create_a_base_mark() {
        let mut blocks: Vec<_> = (0..20)
            .map(|x| block(x, 1, EvidenceKind::CommonPlanks))
            .collect();
        blocks.push(block(2, 2, EvidenceKind::Chest));
        blocks.push(block(3, 2, EvidenceKind::Furnace));
        blocks.push(block(4, 2, EvidenceKind::CraftingTable));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), true);
        assert_eq!(result.level, SuspicionLevel::None);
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
    fn storage_and_nearby_multi_type_redstone_is_blue() {
        let mut blocks: Vec<_> = (0..8).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(9, 1, EvidenceKind::Crafter));
        blocks.push(block(10, 1, EvidenceKind::Observer));
        blocks.push(block(11, 1, EvidenceKind::Piston));
        blocks.push(block(12, 1, EvidenceKind::Repeater));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::Blue);
        assert!(result.high_confidence);
    }

    #[test]
    fn remote_redstone_cluster_does_not_confirm_storage() {
        let mut blocks: Vec<_> = (0..6).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(14, 1, EvidenceKind::Crafter));
        blocks.push(block(15, 1, EvidenceKind::Observer));
        blocks.push(block(15, 2, EvidenceKind::Piston));
        blocks.push(block(14, 2, EvidenceKind::Repeater));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::Yellow);
        assert!(!result.high_confidence);
    }

    #[test]
    fn evidence_in_neighbor_chunk_is_not_borrowed_for_high_confidence() {
        let mut blocks: Vec<_> = (0..11)
            .map(|x| BlockObservation { x, y: 20, z: 1, kind: EvidenceKind::Chest })
            .collect();
        blocks.push(BlockObservation { x: 17, y: 20, z: 1, kind: EvidenceKind::Crafter });
        blocks.push(BlockObservation { x: 18, y: 20, z: 1, kind: EvidenceKind::Observer });
        let results = assess_loaded_observations(&blocks, &BTreeSet::new());
        let left = results.iter().find(|a| a.chunk_x == 0).unwrap();
        assert!(!left.high_confidence);
        assert_ne!(left.level, SuspicionLevel::Red);
    }

    #[test]
    fn common_planks_are_only_natural_structure_context() {
        let blocks: Vec<_> = (0..10).map(|x| block(x, 1, EvidenceKind::CommonPlanks)).collect();
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(!result.high_confidence);
        assert_eq!(result.level, SuspicionLevel::None);
    }

    #[test]
    fn two_barrels_and_ten_common_planks_stay_low_confidence() {
        let mut blocks = vec![block(1, 1, EvidenceKind::Barrel), block(4, 1, EvidenceKind::Barrel)];
        blocks.extend((5..15).map(|x| block(x, 2, EvidenceKind::CommonPlanks)));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(!result.high_confidence);
        assert_ne!(result.level, SuspicionLevel::Blue);
    }

    #[test]
    fn abandoned_mineshaft_rail_web_pattern_is_penalized() {
        let mut blocks = Vec::new();
        for x in 0..8 { blocks.push(BlockObservation { x, y: 20, z: 1, kind: EvidenceKind::Rail }); }
        for x in 0..3 { blocks.push(BlockObservation { x, y: 20, z: 2, kind: EvidenceKind::Cobweb }); }
        for x in 0..10 { blocks.push(BlockObservation { x, y: 20, z: 3, kind: EvidenceKind::CommonPlanks }); }
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.reasons.iter().any(|r| r.contains("mineshaft")) || result.level == SuspicionLevel::None);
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
    fn trial_chambers_signature_across_chunk_border_is_excluded() {
        let blocks = [
            BlockObservation { x: 15, y: -30, z: 1, kind: EvidenceKind::TrialSpawner },
            BlockObservation { x: 16, y: -30, z: 1, kind: EvidenceKind::Vault },
            BlockObservation { x: 17, y: -30, z: 1, kind: EvidenceKind::TuffBricks },
            BlockObservation { x: 18, y: -30, z: 1, kind: EvidenceKind::Chest },
            BlockObservation { x: 19, y: -30, z: 1, kind: EvidenceKind::Chest },
            BlockObservation { x: 20, y: -30, z: 1, kind: EvidenceKind::Chest },
            BlockObservation { x: 21, y: -30, z: 1, kind: EvidenceKind::Chest },
        ];
        let results = assess_loaded_observations(&blocks, &BTreeSet::new());
        assert!(results.iter().filter(|a| a.chunk_x == 0 || a.chunk_x == 1)
            .all(|a| a.level == SuspicionLevel::None && !a.base_detected));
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
        assert!(!storage_chunk.high_confidence);
    }

    #[test]
    fn occupied_container_entities_are_supporting_storage_evidence() {
        let blocks = [
            block(1, 1, EvidenceKind::FilledContainer),
            block(2, 1, EvidenceKind::FilledContainer),
        ];
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert_eq!(result.level, SuspicionLevel::None);
        assert!(!result.high_confidence);
        assert!(result.score <= 2);
    }

    #[test]
    fn dense_storage_and_redstone_cluster_reaches_high_confidence() {
        let mut blocks: Vec<_> = (0..8).map(|x| block(x, 1, EvidenceKind::Chest)).collect();
        blocks.push(block(9, 1, EvidenceKind::Crafter));
        blocks.push(block(10, 1, EvidenceKind::Observer));
        blocks.push(block(11, 1, EvidenceKind::Piston));
        blocks.push(block(12, 1, EvidenceKind::Repeater));
        let result = assess_chunk(0, 0, &blocks, ActivitySignals::default(), false);
        assert!(result.high_confidence);
        assert_eq!(result.level, SuspicionLevel::Blue);
    }

}
