//! The debug options screen's renderer entries (26.3 `DebugRenderer`): the
//! water levels, heightmaps, collision boxes, light levels and sturdy faces
//! around the camera. Lines join the debug gizmos; fills and billboard texts
//! go with the entities' translucent geometry, as the test markers do.
//!
//! No-ops, for want of the data: `chunk_section_paths`,
//! `chunk_section_octree` and `chunk_section_visibility` (Horizon culls on
//! the GPU, with no section occlusion graph or octree),
//! `visualize_chunks_on_server` (the server's chunk statuses),
//! `visualize_sky_light_sections` (the light engine's section data) and
//! `visualize_entity_supporting_blocks` (`Entity.mainSupportingBlockPos`).
use super::Game;
use horizon_client::{
    block_entity_render::vertex_light,
    debug_chart::srgb_lerp,
    gizmos::{self as g, Gizmos},
    hud::HudBatch,
    hud_layout::abgr,
    mesher::Vertex,
    text::Text,
};
use horizon_core::{geometry::Vec3, position::BlockPos};
use horizon_client::duck_radar::{assess_chunk_with_settings, ActivitySignals, BlockObservation, DimensionHint, EvidenceKind, NaturalContext, RadarSettings};
use horizon_world::{collision_context::CollisionContext, heightmap::HeightmapType};

/// `WaterDebugRenderer`'s fill: `ARGB.colorFromFloat(0.15F, 0, 1, 0)`.
const WATER_FILL: u32 = 0x2600_FF00;
/// `SolidFaceRenderer`'s fill (-2130771968).
const SOLID_FACE_FILL: u32 = 0x80FF_0000;
/// `TextGizmo.Style.DEFAULT_SCALE`.
const TEXT_SCALE: f32 = 0.32;
/// `HeightMapRenderer.BOX_HEIGHT`.
const BOX_HEIGHT: f64 = 0.09375;

/// `HeightMapRenderer.getColor`, for the client chunk's heightmaps.
fn heightmap_color(kind: HeightmapType) -> u32 {
    match kind {
        HeightmapType::WorldSurfaceWg => 0xFFFF_FF00,
        HeightmapType::OceanFloorWg => 0xFFFF_00FF,
        HeightmapType::WorldSurface => 0xFF00_B200,
        HeightmapType::OceanFloor => 0xFF00_007F,
        HeightmapType::MotionBlocking => 0xFF00_4C4C,
        HeightmapType::MotionBlockingNoLeaves => 0xFF00_7F7F,
    }
}

/// `BlockPos.betweenClosed` of the cube `radius` around `center`.
fn cube(center: [i32; 3], radius: i32) -> impl Iterator<Item = [i32; 3]> {
    let r = -radius..=radius;
    r.clone().flat_map(move |dy| {
        let r = r.clone();
        r.clone().flat_map(move |dz| {
            r.clone()
                .map(move |dx| [center[0] + dx, center[1] + dy, center[2] + dz])
        })
    })
}

/// A narrow, straight, roofed passage is a stronger tunnel clue than an open cave.
fn tunnel_pattern(air: &[bool], solid: &[bool], height: usize) -> bool {
    let index = |x: usize, y: usize, z: usize| (y * 16 + z) * 16 + x;
    if height < 4 {
        return false;
    }
    for y in 1..height - 2 {
        for z in 1..15 {
            for x in 1..15 {
                for along_x in [true, false] {
                    let mut corridor = true;
                    for step in 0..8 {
                        let (tx, tz) = if along_x { (x + step, z) } else { (x, z + step) };
                        if tx >= 16 || tz >= 16
                            || !air[index(tx, y, tz)]
                            || !air[index(tx, y + 1, tz)]
                            || !solid[index(tx, y - 1, tz)]
                            || !solid[index(tx, y + 2, tz)]
                        {
                            corridor = false;
                            break;
                        }
                        let sides = if along_x {
                            [(tx, z - 1), (tx, z + 1)]
                        } else {
                            [(x - 1, tz), (x + 1, tz)]
                        };
                        if sides.iter().any(|&(sx, sz)| {
                            !solid[index(sx, y, sz)] || !solid[index(sx, y + 1, sz)]
                        }) {
                            corridor = false;
                            break;
                        }
                    }
                    if corridor {
                        return true;
                    }
                }
            }
        }
    }
    false
}

impl Game<'_> {
    /// Scans only loaded chunks near the local player. Results are cached so
    /// the block scan never runs every rendered frame.
    pub(super) fn duck_radar_gizmos(&self, g: &mut Gizmos) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let mut cache = self.duck_radar_cache.borrow_mut();
        if cache.as_ref().map_or(true, |(at, _)| at.elapsed() >= std::time::Duration::from_secs(2)) {
            let center_x = (player.position.x.floor() as i32).div_euclid(16);
            let center_z = (player.position.z.floor() as i32).div_euclid(16);
            let player_y = player.position.y.floor() as i32;
            let scan_min_y = (player_y - 48).max(self.world.bottom_y());
            let scan_max_y = (player_y + 48).min(self.world.top_y());
            let height = (scan_max_y - scan_min_y).max(0) as usize;
            let mut marks = Vec::new();

            for chunk_x in center_x - 2..=center_x + 2 {
                for chunk_z in center_z - 2..=center_z + 2 {
                    let Some(chunk) = self.world.chunks.get(&(chunk_x, chunk_z)) else {
                        continue;
                    };
                    // Do not treat generated structures as player-built activity.
                    let has_structure = {
                        let is_natural = |id: &str| {
                            [
                                "mineshaft", "stronghold", "ancient_city", "woodland_mansion",
                                "ocean_monument", "desert_pyramid", "jungle_pyramid", "igloo",
                                "shipwreck", "buried_treasure", "ruined_portal", "bastion_remnant",
                                "nether_fortress", "end_city", "village", "pillager_outpost",
                                "trial_chambers", "geode",
                            ].iter().any(|name| id.contains(name))
                        };
                        chunk.structure_refs.iter().any(|(id, _)| is_natural(id))
                            || chunk.structure_starts.iter().any(|start| is_natural(&start.name))
                    };
                    let in_trial_chamber = chunk.structure_refs.iter().any(|(id, _)| id.contains("trial_chambers"))
                        || chunk.structure_starts.iter().any(|start| start.name.contains("trial_chambers"));
                    if in_trial_chamber || height < 4 {
                        continue;
                    }

                    let mut observations = Vec::new();
                    let mut air = vec![false; height * 256];
                    let mut solid = vec![false; height * 256];
                    for y in scan_min_y..scan_max_y {
                        for z in 0..16 {
                            for x in 0..16 {
                                let wx = chunk_x * 16 + x;
                                let wz = chunk_z * 16 + z;
                                let facts = self.res.facts().get(self.world.block(wx, y, wz));
                                let name = facts.name.as_ref();
                                let index = (((y - scan_min_y) as usize) * 16 + z as usize) * 16 + x as usize;
                                air[index] = matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air");
                                solid[index] = facts.full_collision;
                                let kind = match name {
                                    "minecraft:chest" => Some(EvidenceKind::Chest),
                                    "minecraft:trapped_chest" => Some(EvidenceKind::TrappedChest),
                                    "minecraft:iron_trapdoor" => Some(EvidenceKind::IronTrapdoor),
                                    "minecraft:oak_planks" | "minecraft:spruce_planks" | "minecraft:birch_planks"
                                    | "minecraft:jungle_planks" | "minecraft:acacia_planks" | "minecraft:dark_oak_planks"
                                    | "minecraft:crimson_planks" | "minecraft:warped_planks" | "minecraft:pale_oak_planks" =>
                                        Some(EvidenceKind::CommonPlanks),
                                    "minecraft:mangrove_planks" | "minecraft:cherry_planks" | "minecraft:bamboo_planks" =>
                                        Some(EvidenceKind::RarePlanks),
                                    "minecraft:quartz_block" | "minecraft:quartz_bricks" | "minecraft:chiseled_quartz_block"
                                    | "minecraft:quartz_pillar" => Some(EvidenceKind::QuartzBlock),
                                    "minecraft:barrel" => Some(EvidenceKind::Barrel),
                                    "minecraft:ender_chest" => Some(EvidenceKind::EnderChest),
                                    "minecraft:furnace" => Some(EvidenceKind::Furnace),
                                    "minecraft:smoker" => Some(EvidenceKind::Smoker),
                                    "minecraft:blast_furnace" => Some(EvidenceKind::BlastFurnace),
                                    "minecraft:hopper" => Some(EvidenceKind::Hopper),
                                    "minecraft:dispenser" => Some(EvidenceKind::Dispenser),
                                    "minecraft:dropper" => Some(EvidenceKind::Dropper),
                                    "minecraft:crafter" => Some(EvidenceKind::Crafter),
                                    "minecraft:spawner" => Some(EvidenceKind::Spawner),
                                    "minecraft:amethyst_cluster" => Some(EvidenceKind::AmethystCluster),
                                    "minecraft:crafting_table" => Some(EvidenceKind::CraftingTable),
                                    "minecraft:enchanting_table" => Some(EvidenceKind::EnchantingTable),
                                    "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil" => Some(EvidenceKind::Anvil),
                                    "minecraft:brewing_stand" => Some(EvidenceKind::BrewingStand),
                                    "minecraft:stonecutter" => Some(EvidenceKind::Stonecutter),
                                    "minecraft:piston" => Some(EvidenceKind::Piston),
                                    "minecraft:sticky_piston" => Some(EvidenceKind::StickyPiston),
                                    "minecraft:observer" => Some(EvidenceKind::Observer),
                                    "minecraft:repeater" => Some(EvidenceKind::Repeater),
                                    "minecraft:comparator" => Some(EvidenceKind::Comparator),
                                    "minecraft:redstone_torch" | "minecraft:redstone_wall_torch" => Some(EvidenceKind::RedstoneTorch),
                                    "minecraft:torch" | "minecraft:wall_torch" | "minecraft:soul_torch"
                                    | "minecraft:soul_wall_torch" | "minecraft:lantern" | "minecraft:soul_lantern" => Some(EvidenceKind::Torch),
                                    "minecraft:loom" | "minecraft:cartography_table" | "minecraft:fletching_table"
                                    | "minecraft:smithing_table" | "minecraft:grindstone" | "minecraft:lectern"
                                    | "minecraft:composter" => Some(EvidenceKind::Workstation),
                                    _ if name.ends_with("_shulker_box") => Some(EvidenceKind::ShulkerBox),
                                    _ if name.ends_with("_concrete") => Some(EvidenceKind::Concrete),
                                    _ if name.ends_with("_stained_glass") => Some(EvidenceKind::StainedGlass),
                                    _ if name.ends_with("_glass") => Some(EvidenceKind::Glass),
                                    _ if name.ends_with("_hanging_sign") => Some(EvidenceKind::HangingSign),
                                    _ if name.ends_with("_wall_sign") || name.ends_with("_sign") => Some(EvidenceKind::Sign),
                                    _ if name.ends_with("_banner") => Some(EvidenceKind::Banner),
                                    _ if name.ends_with("_bed") => Some(EvidenceKind::Bed),
                                    _ if name == "minecraft:item_frame" => Some(EvidenceKind::ItemFrame),
                                    _ if name == "minecraft:glow_item_frame" => Some(EvidenceKind::GlowItemFrame),
                                    _ if name.ends_with("_wool") => Some(EvidenceKind::Wool),
                                    _ if name.ends_with("_terracotta") => Some(EvidenceKind::Terracotta),
                                    _ => None,
                                };
                                if let Some(kind) = kind {
                                    observations.push(BlockObservation { x: wx, y, z: wz, kind });
                                }
                            }
                        }
                    }

                    let tunnel = tunnel_pattern(&air, &solid, height);
                    let changed = self.destroying.values().filter(|(pos, _, _)| {
                        pos[0].div_euclid(16) == chunk_x && pos[2].div_euclid(16) == chunk_z
                    }).count().min(u16::MAX as usize) as u16;
                    let center = [
                        f64::from(chunk_x * 16 + 8),
                        f64::from(player_y),
                        f64::from(chunk_z * 16 + 8),
                    ];
                    let player_nearby = self.remote.as_ref()
                        .is_some_and(|remote| remote.player_near(center, 24.0));
                    let natural = NaturalContext {
                        structure_probability: if has_structure { 85 } else { 0 },
                        ..NaturalContext::default()
                    };
                    let settings = RadarSettings::default();
                    let assessment = assess_chunk_with_settings(
                        chunk_x, chunk_z, &observations,
                        ActivitySignals {
                            observed_block_changes: changed,
                            player_nearby,
                            tunnel_pattern: tunnel,
                        },
                        in_trial_chamber, natural, &settings,
                    );
                    if assessment.level.argb().is_some() {
                        marks.push(assessment);
                    }
                }
            }
            *cache = Some((std::time::Instant::now(), marks));
        }

        if let Some((_, marks)) = cache.as_ref() {
            let min_y = f64::from((player.position.y.floor() as i32 - 48).max(self.world.bottom_y()));
            let max_y = f64::from((player.position.y.floor() as i32 + 48).min(self.world.top_y()));
            for assessment in marks {
                let (chunk_x, chunk_z) = (assessment.chunk_x, assessment.chunk_z);
                let Some(color) = assessment.level.argb() else { continue; };
                g.cuboid_on_top(
                    [f64::from(chunk_x * 16), min_y, f64::from(chunk_z * 16)],
                    [f64::from(chunk_x * 16 + 16), max_y, f64::from(chunk_z * 16 + 16)],
                    color,
                    g::STROKE_WIDTH + 1.0,
                );
            }
        }
    }


    /// Highlights storage and utility blocks in loaded nearby chunks.
    pub(super) fn block_esp_gizmos(&self, g: &mut Gizmos) {
        let Some(player) = self.player.as_ref() else { return; };
        let mut cache = self.block_esp_cache.borrow_mut();
        if cache.as_ref().map_or(true, |(at, _)| at.elapsed() >= std::time::Duration::from_secs(2)) {
            let center_x = (player.position.x.floor() as i32).div_euclid(16);
            let center_z = (player.position.z.floor() as i32).div_euclid(16);
            let player_y = player.position.y.floor() as i32;
            let min_y = (player_y - 48).max(self.world.bottom_y());
            let max_y = (player_y + 48).min(self.world.top_y());
            let mut found = Vec::new();
            for cx in center_x - 2..=center_x + 2 {
                for cz in center_z - 2..=center_z + 2 {
                    if !self.world.chunks.contains_key(&(cx, cz)) { continue; }
                    for y in min_y..max_y {
                        for z in 0..16 {
                            for x in 0..16 {
                                let wx = cx * 16 + x;
                                let wz = cz * 16 + z;
                                let name = self.res.facts().get(self.world.block(wx, y, wz)).name.as_ref();
                                let color = match name {
                                    "minecraft:chest" | "minecraft:trapped_chest" => Some(0xFFFFD54F),
                                    "minecraft:barrel" => Some(0xFFFFA726),
                                    "minecraft:hopper" => Some(0xFF80DEEA),
                                    "minecraft:furnace" | "minecraft:smoker" | "minecraft:blast_furnace" => Some(0xFFFF8A65),
                                    "minecraft:dispenser" | "minecraft:dropper" | "minecraft:crafter" => Some(0xFFCE93D8),
                                    "minecraft:ender_chest" => Some(0xFFBA68C8),
                                    _ if name.ends_with("_shulker_box") => Some(0xFFBA68C8),
                                    _ => None,
                                };
                                if let Some(color) = color { found.push(([wx, y, wz], color)); }
                            }
                        }
                    }
                }
            }
            *cache = Some((std::time::Instant::now(), found));
        }
        if let Some((_, blocks)) = cache.as_ref() {
            for (pos, color) in blocks {
                let [x, y, z] = *pos;
                g.cuboid_on_top(
                    [f64::from(x), f64::from(y), f64::from(z)],
                    [f64::from(x + 1), f64::from(y + 1), f64::from(z + 1)],
                    *color,
                    g::STROKE_WIDTH + 1.0,
                );
            }
        }
    }

    /// Independent spawner locator. It only inspects already-loaded nearby chunks and caches
    /// results so the scan does not run on every rendered frame.
    pub(super) fn spawner_scanner_gizmos(&self, g: &mut Gizmos) {
        let Some(player) = self.player.as_ref() else { return; };
        let mut cache = self.spawner_scan_cache.borrow_mut();
        if cache.as_ref().map_or(true, |(at, _)| at.elapsed() >= std::time::Duration::from_secs(2)) {
            let center_x = (player.position.x.floor() as i32).div_euclid(16);
            let center_z = (player.position.z.floor() as i32).div_euclid(16);
            let player_y = player.position.y.floor() as i32;
            let min_y = (player_y - 48).max(self.world.bottom_y());
            let max_y = (player_y + 48).min(self.world.top_y());
            let mut found = Vec::new();
            for cx in center_x - 2..=center_x + 2 {
                for cz in center_z - 2..=center_z + 2 {
                    if !self.world.chunks.contains_key(&(cx, cz)) { continue; }
                    for y in min_y..max_y {
                        for z in 0..16 {
                            for x in 0..16 {
                                let wx = cx * 16 + x;
                                let wz = cz * 16 + z;
                                let facts = self.res.facts().get(self.world.block(wx, y, wz));
                                if facts.name.as_ref() == "minecraft:spawner" {
                                    found.push([wx, y, wz]);
                                }
                            }
                        }
                    }
                }
            }
            *cache = Some((std::time::Instant::now(), found));
        }
        if let Some((_, positions)) = cache.as_ref() {
            for [x, y, z] in positions {
                g.cuboid_on_top(
                    [f64::from(*x), f64::from(*y), f64::from(*z)],
                    [f64::from(*x + 1), f64::from(*y + 1), f64::from(*z + 1)],
                    0xFFFF55FF,
                    g::STROKE_WIDTH + 1.0,
                );
            }
        }
    }

    /// Small top-right list of the nearest suspicious loaded chunks.
    pub(super) fn draw_duck_radar_panel(&self, batch: &mut HudBatch) {
        let Some(player) = self.player.as_ref() else { return; };
        let cache = self.duck_radar_cache.borrow();
        let Some((_, assessments)) = cache.as_ref() else { return; };

        let mut nearest: Vec<_> = assessments.iter().collect();
        nearest.sort_by(|a, b| {
            let distance = |item: &horizon_client::duck_radar::ChunkAssessment| {
                let dx = f64::from(item.chunk_x * 16 + 8) - player.position.x;
                let dz = f64::from(item.chunk_z * 16 + 8) - player.position.z;
                dx.mul_add(dx, dz * dz)
            };
            distance(a).total_cmp(&distance(b))
        });
        nearest.truncate(5);

        let width = 164.0_f32;
        let row_height = 23.0_f32;
        let height = 25.0 + row_height * nearest.len().max(1) as f32;
        let x = (batch.width - width - 7.0).max(4.0);
        let y = 7.0;
        batch.fill(&self.gui.atlas, x, y, width, height, 0xD9161D29);
        batch.fill(&self.gui.atlas, x, y, width, 19.0, 0xF0263445);
        batch.text(&self.gui.atlas, "DUCK RADAR", x + 7.0, y + 6.0, 0xFFFFFFFF, true);

        if nearest.is_empty() {
            batch.text(&self.gui.atlas, "No suspicious chunks", x + 7.0, y + 25.0, 0xFFB8C4D4, true);
            return;
        }
        for (index, item) in nearest.iter().enumerate() {
            let row_y = y + 24.0 + index as f32 * row_height;
            let color = item.level.argb().unwrap_or(0xFFB8C4D4);
            let dx = f64::from(item.chunk_x * 16 + 8) - player.position.x;
            let dz = f64::from(item.chunk_z * 16 + 8) - player.position.z;
            let distance = dx.mul_add(dx, dz * dz).sqrt() as i32;
            batch.fill(&self.gui.atlas, x + 7.0, row_y + 2.0, 5.0, 5.0, color);
            let label = format!("{} {}  {}m  S{}", item.chunk_x, item.chunk_z, distance, item.score);
            batch.text(&self.gui.atlas, &label, x + 17.0, row_y, 0xFFE5EAF2, true);
            let reason = item.families.iter().map(|family| family.label()).collect::<Vec<_>>().join(" + ");
            if !reason.is_empty() {
                batch.text(&self.gui.atlas, &reason, x + 17.0, row_y + 10.0, 0xFFB8C4D4, true);
            }
        }
    }

    /// `CollisionBoxRenderer`: the block collisions within 6 of the camera
    /// entity's box, white.
    pub(super) fn debug_renderer_gizmos(&self, g: &mut Gizmos) {
        if !self.debug_entry("visualize_collision_boxes") {
            return;
        }
        let Some(p) = &self.player else {
            return;
        };
        let bounds = p.bounds().inflate(Vec3::new(6.0, 6.0, 6.0));
        let (lo, hi) = (bounds.min_position(), bounds.max_position());
        let mut scene = horizon_client::collisions::SceneCollisions {
            world: &self.world,
            binding: self.collision,
            subject: None,
        };
        for y in lo.y.floor() as i32..=hi.y.floor() as i32 {
            for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                    let Ok(shape) = self.collision.collision_shape_with_context(
                        &mut scene,
                        self.world.block(x, y, z),
                        BlockPos::new(x, y, z),
                        &CollisionContext::empty(false),
                    ) else {
                        continue;
                    };
                    let at = [f64::from(x), f64::from(y), f64::from(z)];
                    for b in shape.boxes() {
                        let (min, max) = (b.min_position(), b.max_position());
                        g.cuboid(
                            [at[0] + min.x, at[1] + min.y, at[2] + min.z],
                            [at[0] + max.x, at[1] + max.y, at[2] + max.z],
                            g::WHITE,
                            g::STROKE_WIDTH,
                        );
                    }
                }
            }
        }
    }

    /// The fill and text renderers' geometry for this frame.
    pub(super) fn debug_renderer_geometry(&mut self, camera: glam::DVec3, out: &mut Vec<Vertex>) {
        let water = self.debug_entry("visualize_water_levels");
        let heightmap = self.debug_entry("visualize_heightmap");
        let block_light = self.debug_entry("visualize_block_light_levels");
        let sky_light = self.debug_entry("visualize_sky_light_levels");
        let solid = self.debug_entry("visualize_solid_faces");
        let Some(p) = &self.player else {
            return;
        };
        if !(water || heightmap || block_light || sky_light || solid) {
            return;
        }
        let feet = [p.position.x, p.position.y, p.position.z].map(|v| v.floor() as i32);
        let eye = camera.to_array().map(|v| v.floor() as i32);
        let mut fills: Vec<([[f64; 3]; 4], u32)> = Vec::new();
        let mut texts: Vec<([f64; 3], String, u32)> = Vec::new();
        if water {
            self.water_level_shapes(feet, &mut fills, &mut texts);
        }
        if heightmap {
            self.heightmap_shapes(eye, &mut fills);
        }
        if block_light || sky_light {
            light_level_texts(self, eye, block_light, sky_light, &mut texts);
        }
        if solid {
            self.solid_face_shapes(eye, &mut fills);
        }
        let start = out.len();
        self.mark_translucent_entity(start, "");
        let light = vertex_light(0xFF);
        let mut white = HudBatch::scratch([1, 1]);
        for (quad, color) in fills {
            // A plain colour: the atlas's white pixel at the fill's colour
            // (the batch takes ABGR).
            white.vertices.clear();
            white.fill(&self.gui.atlas, 0.0, 0.0, 1.0, 1.0, abgr(color));
            let Some(v) = white.vertices.first().copied() else {
                continue;
            };
            for corner in quad {
                out.push(Vertex {
                    normal: [0; 4],
                    pos: (glam::DVec3::from_array(corner) - camera)
                        .as_vec3()
                        .to_array(),
                    uv: v.uv,
                    layer: 0,
                    color: v.color,
                    light,
                    glint_uv: [0.0, 0.0],
                });
            }
        }
        // `Gizmos.billboardText`: centred, without a background.
        let mut patches = Vec::new();
        for (at, text, color) in texts {
            patches.extend(self.name_tag_quads(
                glam::DVec3::from_array(at) - camera,
                &[(Text::literal(text).with_color(color & 0xFF_FFFF), 0.0)],
                color >> 24,
                false,
                2,
                0,
                g::billboard_text_unit(TEXT_SCALE),
                out,
            ));
        }
        self.map_patches.extend(patches);
    }

    /// `WaterDebugRenderer`: each water block within 10 of the feet filled
    /// to its height, with its amount over it.
    fn water_level_shapes(
        &self,
        feet: [i32; 3],
        fills: &mut Vec<([[f64; 3]; 4], u32)>,
        texts: &mut Vec<([f64; 3], String, u32)>,
    ) {
        use horizon_client::blocks::Fluid;
        for pos in cube(feet, 10) {
            let f = self
                .res
                .facts()
                .get(self.world.block(pos[0], pos[1], pos[2]));
            if f.fluid != Fluid::Water {
                continue;
            }
            let Some((height, _)) = self.fluid_height_of(pos[0], pos[1], pos[2], None) else {
                continue;
            };
            let [x, y, z] = pos.map(f64::from);
            let top = y + f64::from(height);
            let (lo, hi) = (f64::from(0.01f32), f64::from(0.99f32));
            fills.extend(
                g::cuboid_fill_quads([x + lo, y + lo, z + lo], [x + hi, top, z + hi])
                    .map(|q| (q, WATER_FILL)),
            );
            // FluidState.getAmount: a source holds 8, a flowing one its level.
            texts.push((
                [x + 0.5, top, z + 0.5],
                f.fluid_level.to_string(),
                0xFF00_0000,
            ));
        }
    }

    /// `HeightMapRenderer`: the client chunk's heightmaps of the 5x5 chunks
    /// around the camera, a small box per column, stacked by type.
    fn heightmap_shapes(&self, eye: [i32; 3], fills: &mut Vec<([[f64; 3]; 4], u32)>) {
        let (cx, cz) = (eye[0] >> 4, eye[2] >> 4);
        for chunk_x in cx - 2..=cx + 2 {
            for chunk_z in cz - 2..=cz + 2 {
                if !self.world.chunks.contains_key(&(chunk_x, chunk_z)) {
                    continue;
                }
                for kind in HeightmapType::ALL
                    .into_iter()
                    .filter(|k| k.send_to_client())
                {
                    let color = heightmap_color(kind);
                    for x in chunk_x * 16..chunk_x * 16 + 16 {
                        for z in chunk_z * 16..chunk_z * 16 + 16 {
                            let height = f64::from(self.column_height(kind, x, z))
                                + f64::from(kind as u8) * BOX_HEIGHT;
                            let (x, z) = (f64::from(x), f64::from(z));
                            fills.extend(
                                g::cuboid_fill_quads(
                                    [x + 0.25, height, z + 0.25],
                                    [x + 0.75, height + BOX_HEIGHT, z + 0.75],
                                )
                                .map(|q| (q, color)),
                            );
                        }
                    }
                }
            }
        }
    }

    /// `SolidFaceRenderer`: each outline box of the blocks within 6 of the
    /// camera, grown by 0.002, with its sides that are sturdy filled.
    fn solid_face_shapes(&self, eye: [i32; 3], fills: &mut Vec<([[f64; 3]; 4], u32)>) {
        // In SolidFaceRenderer's order (WEST, SOUTH, EAST, NORTH, DOWN, UP):
        // the Direction ordinal and the side's quad in `cuboid_fill_quads`.
        const SIDES: [(u8, usize); 6] = [(4, 1), (3, 3), (5, 0), (2, 2), (0, 5), (1, 4)];
        for pos in cube(eye, 6) {
            let state = self.world.block(pos[0], pos[1], pos[2]);
            let f = self.res.facts().get(state);
            if &*f.name == "minecraft:air" || f.sturdy_full == 0 {
                continue;
            }
            let at = pos.map(f64::from);
            for b in f.outline.iter() {
                let min = [at[0] + b[0], at[1] + b[1], at[2] + b[2]].map(|v| v - 0.002);
                let max = [at[0] + b[3], at[1] + b[4], at[2] + b[5]].map(|v| v + 0.002);
                let quads = g::cuboid_fill_quads(min, max);
                for (direction, side) in SIDES {
                    if f.sturdy_full & (1 << direction) != 0 {
                        fills.push((quads[side], SOLID_FACE_FILL));
                    }
                }
            }
        }
    }
}

/// `LightDebugRenderer`: within 10 of the camera, the sky light where it
/// isn't full and the block light where there is some (the light engine's
/// section data, drawn with them in vanilla, Horizon doesn't keep).
fn light_level_texts(
    game: &Game<'_>,
    eye: [i32; 3],
    block: bool,
    sky: bool,
    texts: &mut Vec<([f64; 3], String, u32)>,
) {
    for pos in cube(eye, 10) {
        let light = game.world.light(pos[0], pos[1], pos[2]);
        let (sky_light, block_light) = (light >> 4, light & 15);
        let [x, y, z] = pos.map(f64::from);
        if sky_light != 15 && sky {
            let color = srgb_lerp(f32::from(sky_light) / 15.0, 0xFF00_00FF, 0xFF00_FFFF);
            texts.push(([x + 0.5, y + 0.25, z + 0.5], sky_light.to_string(), color));
        }
        if block && block_light != 0 {
            let color = srgb_lerp(f32::from(block_light) / 15.0, 0xFFAA_0000, 0xFFFF_FF00);
            texts.push(([x + 0.5, y + 0.5, z + 0.5], block_light.to_string(), color));
        }
    }
}

#[cfg(test)]
mod duck_radar_tunnel_tests {
    use super::tunnel_pattern;

    #[test]
    fn recognizes_a_roofed_eight_block_tunnel() {
        let height = 12;
        let mut air = vec![false; height * 256];
        let mut solid = vec![false; height * 256];
        let index = |x: usize, y: usize, z: usize| (y * 16 + z) * 16 + x;
        for x in 2..10 {
            air[index(x, 5, 8)] = true;
            air[index(x, 6, 8)] = true;
            solid[index(x, 4, 8)] = true;
            solid[index(x, 7, 8)] = true;
            solid[index(x, 5, 7)] = true;
            solid[index(x, 6, 7)] = true;
            solid[index(x, 5, 9)] = true;
            solid[index(x, 6, 9)] = true;
        }
        assert!(tunnel_pattern(&air, &solid, height));
    }

    #[test]
    fn does_not_recognize_an_open_cave_as_a_tunnel() {
        let height = 12;
        let air = vec![true; height * 256];
        let solid = vec![false; height * 256];
        assert!(!tunnel_pattern(&air, &solid, height));
    }
}
