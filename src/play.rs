//! Interactive desktop gameplay & live preview runtime for `rndr-script`.
//!
//! - [`PlayController`] is 100% headless and GPU-free so every camera, click-to-move,
//!   formation, and zone-switching mechanic can be unit-tested without a display.
//! - [`launch_interactive`] (behind `--features render`) opens a native `winit` + `wgpu`
//!   desktop window via `rndr_render::run`, overlays a toggleable tactical HUD, and ticks
//!   [`PlayController`] every frame.

use std::collections::{BTreeMap, HashSet};

use anyhow::{Result, bail};
use rndr_core::{Color, Input, KeyCode, PointerButton};
use rndr_motion::glam::{Quat, Vec3};
use rndr_motion::{OrbitCamera, Terrain, WorldDecal};

use crate::lower::Bundle;
use crate::lower::scene3d::{PlayableActor, PlayableScene};

/// Tactical party movement formation cycled with `F`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormationKind {
    Diamond,
    Line,
    Wedge,
}

impl FormationKind {
    pub fn next(self) -> Self {
        match self {
            Self::Diamond => Self::Line,
            Self::Line => Self::Wedge,
            Self::Wedge => Self::Diamond,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Diamond => "Diamond",
            Self::Line => "Line",
            Self::Wedge => "Wedge",
        }
    }

    /// Compute local `(right, back)` offsets in meters for slot `idx` of `count` allies.
    pub fn slot_offset(self, idx: usize, count: usize) -> (f32, f32) {
        if count <= 1 {
            return (0.0, 0.0);
        }
        match self {
            Self::Diamond => match idx % 4 {
                0 => (0.0, -0.95),
                1 => (-1.15, 0.45),
                2 => (1.15, 0.45),
                _ => (0.0, 1.55),
            },
            Self::Line => {
                let half = (count.saturating_sub(1)) as f32 * 0.5;
                let x = (idx as f32 - half) * 1.35;
                (x, 0.0)
            }
            Self::Wedge => {
                if idx == 0 {
                    (0.0, -1.0)
                } else {
                    let rank = idx.div_ceil(2) as f32;
                    let side = if idx % 2 == 1 { -1.0 } else { 1.0 };
                    (side * rank * 1.15, rank * 0.95 - 0.6)
                }
            }
        }
    }
}

/// Interactive gameplay controller for any compiled [`Bundle`] containing `scene3d` declarations.
#[derive(Debug)]
pub struct PlayController {
    bundle: Bundle,
    scene_names: Vec<String>,
    active_idx: usize,
    cached_scenes: BTreeMap<usize, PlayableScene>,
    camera: OrbitCamera,
    default_camera: OrbitCamera,
    saved_ortho_height: f32,
    held_keys: HashSet<KeyCode>,
    formation: FormationKind,
    move_goal: Option<Vec3>,
    elapsed: f32,
    paused: bool,
    show_hud: bool,
    prev_pointer: Option<[f32; 2]>,
    dragging_orbit: bool,
    quit_requested: bool,
}

impl PlayController {
    /// Initialize a playable session starting on `initial_scene` (or the first declared `scene3d`).
    pub fn new(bundle: Bundle, initial_scene: Option<&str>) -> Result<Self> {
        let scene_names: Vec<String> = bundle.scenes3d.keys().cloned().collect();
        if scene_names.is_empty() {
            bail!("no `scene3d` declarations found in bundle");
        }
        let active_idx = if let Some(target) = initial_scene {
            scene_names
                .iter()
                .position(|n| n == target)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "scene '{target}' not found (available: {})",
                        scene_names.join(", ")
                    )
                })?
        } else {
            0
        };

        let mut controller = Self {
            bundle,
            scene_names,
            active_idx,
            cached_scenes: BTreeMap::new(),
            camera: OrbitCamera::default(),
            default_camera: OrbitCamera::default(),
            saved_ortho_height: 15.0,
            held_keys: HashSet::new(),
            formation: FormationKind::Diamond,
            move_goal: None,
            elapsed: 0.0,
            paused: false,
            show_hud: true,
            prev_pointer: None,
            dragging_orbit: false,
            quit_requested: false,
        };
        controller.load_scene_index(active_idx)?;
        Ok(controller)
    }

    /// Names of all playable `scene3d` zones in deterministic order.
    pub fn scene_names(&self) -> &[String] {
        &self.scene_names
    }

    /// Active zone index (`0..scene_names().len()`).
    pub fn active_index(&self) -> usize {
        self.active_idx
    }

    /// Active zone name.
    pub fn active_name(&self) -> &str {
        &self.scene_names[self.active_idx]
    }

    /// Active camera state.
    pub fn camera(&self) -> OrbitCamera {
        self.camera
    }

    /// Active formation mode.
    pub fn formation(&self) -> FormationKind {
        self.formation
    }

    /// Current click-to-move goal marker (if any).
    pub fn move_goal(&self) -> Option<Vec3> {
        self.move_goal
    }

    /// Whether simulation time is paused.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Whether the on-screen HUD overlay should be shown.
    pub fn show_hud(&self) -> bool {
        self.show_hud
    }

    /// Whether the user pressed Escape to quit.
    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    /// Borrow the active [`PlayableScene`].
    pub fn active_scene(&self) -> &PlayableScene {
        self.cached_scenes
            .get(&self.active_idx)
            .expect("active scene must be loaded")
    }

    /// Mutably borrow the active [`PlayableScene`].
    pub fn active_scene_mut(&mut self) -> &mut PlayableScene {
        self.cached_scenes
            .get_mut(&self.active_idx)
            .expect("active scene must be loaded")
    }

    /// Switch to another zone by index (lazy-builds and caches the zone on first visit).
    pub fn switch_scene(&mut self, idx: usize) -> Result<bool> {
        if idx >= self.scene_names.len() || idx == self.active_idx {
            return Ok(false);
        }
        self.load_scene_index(idx)?;
        Ok(true)
    }

    fn load_scene_index(&mut self, idx: usize) -> Result<()> {
        if !self.cached_scenes.contains_key(&idx) {
            let name = &self.scene_names[idx];
            let spec = &self.bundle.scenes3d[name];
            let built = spec.build_playable_scene(
                0.0,
                &self.bundle.materials,
                &self.bundle.characters,
                &self.bundle.assets,
            )?;
            self.cached_scenes.insert(idx, built);
        }
        self.active_idx = idx;
        let ps = self
            .cached_scenes
            .get_mut(&idx)
            .expect("scene just inserted");
        self.camera = ps.default_camera;
        self.default_camera = ps.default_camera;
        self.saved_ortho_height = ps.default_camera.ortho_height.unwrap_or(15.0);
        self.move_goal = None;
        ps.scene.camera = self.camera;
        ps.scene.camera_cut = true;
        Ok(())
    }

    /// Top HUD status string describing the active zone, camera projection, and party formation.
    pub fn hud_title_line(&self) -> String {
        let total = self.scene_names.len();
        let proj = if self.camera.ortho_height.is_some() {
            "Ortho"
        } else {
            "Persp"
        };
        let state = if self.paused { " [PAUSED]" } else { "" };
        let allies = self
            .active_scene()
            .actors
            .iter()
            .filter(|a| a.is_ally)
            .count();
        format!(
            "rndr-script  |  [{}/{}] {}  |  Party: {} ({})  |  Cam: {}{}",
            self.active_idx + 1,
            total,
            self.active_name(),
            allies,
            self.formation.label(),
            proj,
            state
        )
    }

    /// Bottom HUD controls legend string.
    pub fn hud_controls_line(&self) -> String {
        let zone_hint = if self.scene_names.len() > 1 {
            format!("1-{}/Tab Zone  |  ", self.scene_names.len().min(9))
        } else {
            String::new()
        };
        format!(
            "LMB Move Party  |  WASD Pan  |  RMB-Drag/Q/E Orbit  |  Scroll Zoom  |  {zone_hint}F Formation  |  O Ortho  |  R Reset  |  Space Pause  |  H HUD"
        )
    }

    /// Advance one interactive simulation frame given `input`, logical `viewport` `[w, h]`, and `dt` seconds.
    pub fn step(&mut self, input: &Input, viewport: [f32; 2], dt: f32) -> Result<()> {
        let dt = dt.clamp(0.0, 0.1);
        let mut camera_cut = false;
        let mut pending_switch: Option<usize> = None;

        // 1. Process keyboard events (held state + one-shot triggers).
        for ev in &input.keys {
            let Some(code) = ev.code else {
                continue;
            };
            if ev.released {
                self.held_keys.remove(&code);
                continue;
            }
            let first_press = !ev.repeat;
            self.held_keys.insert(code);
            if !first_press {
                continue;
            }
            match code {
                KeyCode::Escape => self.quit_requested = true,
                KeyCode::Space => self.paused = !self.paused,
                KeyCode::Letter('h') => self.show_hud = !self.show_hud,
                KeyCode::Letter('f') => {
                    self.formation = self.formation.next();
                    if let Some(goal) = self.move_goal {
                        self.assign_party_targets(goal);
                    }
                }
                KeyCode::Letter('o') => {
                    if let Some(oh) = self.camera.ortho_height.take() {
                        self.saved_ortho_height = oh;
                    } else {
                        self.camera.ortho_height = Some(self.saved_ortho_height.max(4.0));
                    }
                    camera_cut = true;
                }
                KeyCode::Letter('r') => {
                    self.camera = self.default_camera;
                    camera_cut = true;
                }
                KeyCode::Tab => {
                    if self.scene_names.len() > 1 {
                        let next = if input.shift {
                            (self.active_idx + self.scene_names.len() - 1) % self.scene_names.len()
                        } else {
                            (self.active_idx + 1) % self.scene_names.len()
                        };
                        pending_switch = Some(next);
                    }
                }
                KeyCode::Digit(d) if (1..=9).contains(&d) => {
                    let target_idx = (d - 1) as usize;
                    if target_idx < self.scene_names.len() {
                        pending_switch = Some(target_idx);
                    }
                }
                _ => {}
            }
        }

        if let Some(next_idx) = pending_switch
            && self.switch_scene(next_idx)?
        {
            camera_cut = true;
        }

        // 2. Keyboard camera pan (WASD / Arrow keys) & yaw orbit (Q / E).
        let pan_scale = self
            .camera
            .ortho_height
            .map_or(self.camera.distance * 0.42, |oh| oh * 0.72)
            .clamp(4.0, 26.0);
        let mut pan_right = 0.0_f32;
        let mut pan_forward = 0.0_f32;
        if self.is_held(KeyCode::Letter('w')) || self.is_held(KeyCode::ArrowUp) {
            pan_forward += 1.0;
        }
        if self.is_held(KeyCode::Letter('s')) || self.is_held(KeyCode::ArrowDown) {
            pan_forward -= 1.0;
        }
        if self.is_held(KeyCode::Letter('d')) || self.is_held(KeyCode::ArrowRight) {
            pan_right += 1.0;
        }
        if self.is_held(KeyCode::Letter('a')) || self.is_held(KeyCode::ArrowLeft) {
            pan_right -= 1.0;
        }
        if pan_right.abs() > 0.0 || pan_forward.abs() > 0.0 {
            let eye = self.camera.eye();
            let mut fwd = self.camera.target - eye;
            fwd.y = 0.0;
            let fwd = if fwd.length_squared() > 1e-6 {
                fwd.normalize()
            } else {
                -Vec3::Z
            };
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let dir = (fwd * pan_forward + right * pan_right).normalize_or_zero();
            self.camera.target += dir * pan_scale * dt;
            if let Some(ter) = self.active_scene().scene.terrain.as_ref() {
                let half = ter.size * 0.48;
                self.camera.target.x = self.camera.target.x.clamp(-half, half);
                self.camera.target.z = self.camera.target.z.clamp(-half, half);
            }
        }
        if self.is_held(KeyCode::Letter('q')) {
            self.camera.yaw -= 1.35 * dt;
        }
        if self.is_held(KeyCode::Letter('e')) {
            self.camera.yaw += 1.35 * dt;
        }

        // 3. Pointer orbit (Right or Middle drag), zoom (scroll), and Left-click tactical move!
        let pointer = input.pointer;
        if pointer.pressed && matches!(pointer.button, PointerButton::Right | PointerButton::Middle)
        {
            self.dragging_orbit = true;
            self.prev_pointer = Some(pointer.position);
        }
        if pointer.released || !pointer.down {
            self.dragging_orbit = false;
        }
        if self.dragging_orbit
            && pointer.down
            && let Some(prev) = self.prev_pointer
        {
            let dx = pointer.position[0] - prev[0];
            let dy = pointer.position[1] - prev[1];
            self.camera.yaw -= dx * 0.0065;
            self.camera.pitch = (self.camera.pitch + dy * 0.0055).clamp(0.18, 1.38);
        }
        self.prev_pointer = Some(pointer.position);

        if input.scroll[1].abs() > 1e-4 {
            let zoom_factor = (1.0 - input.scroll[1] * 0.0025).clamp(0.72, 1.35);
            if let Some(oh) = self.camera.ortho_height.as_mut() {
                *oh = (*oh * zoom_factor).clamp(5.0, 48.0);
                self.saved_ortho_height = *oh;
            } else {
                self.camera.distance = (self.camera.distance * zoom_factor).clamp(5.0, 68.0);
            }
        }

        if pointer.pressed && pointer.button == PointerButton::Left {
            let w = viewport[0].max(1.0);
            let h = viewport[1].max(1.0);
            let uv = [
                (pointer.position[0] / w).clamp(0.0, 1.0),
                (pointer.position[1] / h).clamp(0.0, 1.0),
            ];
            let aspect = w / h;
            if let Some(hit) = self.pick_ground(uv, aspect) {
                self.move_goal = Some(hit);
                self.assign_party_targets(hit);
            }
        }

        // 4. Advance simulation time, water waves, wind sway, and actor marching.
        if !self.paused {
            self.elapsed += dt;
            let elapsed = self.elapsed;
            let move_goal = self.move_goal;
            let camera = self.camera;

            let ps = self.active_scene_mut();
            if let Some(water) = ps.scene.water.as_mut() {
                water.time += dt;
            }
            if let Some(veg) = ps.scene.vegetation.as_mut() {
                veg.wind_time += dt;
            }

            let terrain = ps.scene.terrain.clone();
            let mut any_moving = false;
            for actor in &mut ps.actors {
                if let Some(goal) = actor.target_pos {
                    let to = Vec3::new(goal.x - actor.position.x, 0.0, goal.z - actor.position.z);
                    let dist = to.length();
                    if dist > 0.06 {
                        any_moving = true;
                        let speed = 4.6_f32;
                        let step_dist = (speed * dt).min(dist);
                        let dir = to / dist;
                        actor.position.x += dir.x * step_dist;
                        actor.position.z += dir.z * step_dist;
                        if actor.on_terrain
                            && let Some(ter) = terrain.as_ref()
                        {
                            actor.position.y =
                                ter.height_at(actor.position.x, actor.position.z) + actor.y_offset;
                        } else {
                            let t = (step_dist / dist).clamp(0.0, 1.0);
                            actor.position.y += (goal.y - actor.position.y) * t;
                        }
                        let desired_yaw = dir.x.atan2(dir.z);
                        let delta = shortest_angle_delta(actor.facing_rad, desired_yaw);
                        actor.facing_rad += delta * (12.0 * dt).clamp(0.0, 1.0);
                        actor.walk_phase += dt * 11.0;
                    } else {
                        actor.position.x = goal.x;
                        actor.position.z = goal.z;
                        if actor.on_terrain
                            && let Some(ter) = terrain.as_ref()
                        {
                            actor.position.y =
                                ter.height_at(actor.position.x, actor.position.z) + actor.y_offset;
                        }
                        actor.target_pos = None;
                        actor.walk_phase = 0.0;
                    }
                }
                apply_actor_transform(actor, &mut ps.scene.cubes);
            }

            // Rebuild live tactical decals (base env decals + actor rings + pulsing move marker).
            ps.scene.decals.clear();
            ps.scene.decals.extend(ps.base_decals.iter().copied());
            for actor in &ps.actors {
                if let Some(ring_color) = actor.ring_color {
                    let mut ring =
                        WorldDecal::selection_ring(actor.position, actor.ring_radius, ring_color)
                            .with_rotation(Quat::from_rotation_y(actor.facing_rad))
                            .with_phase(elapsed * 1.4);
                    ring.half_extents.y = 0.28;
                    ps.scene.decals.push(ring);
                }
            }
            if let Some(goal) = move_goal {
                let mut marker = WorldDecal::move_marker(goal, 0.72, Color::rgb(0.98, 0.84, 0.28))
                    .with_phase(elapsed * 3.2)
                    .with_opacity(if any_moving { 0.92 } else { 0.45 });
                marker.half_extents.y = 0.32;
                ps.scene.decals.push(marker);
            }

            ps.scene.camera = camera;
            ps.scene.camera_cut = camera_cut;
        } else {
            let camera = self.camera;
            let ps = self.active_scene_mut();
            ps.scene.camera = camera;
            ps.scene.camera_cut = camera_cut;
        }

        Ok(())
    }

    fn is_held(&self, code: KeyCode) -> bool {
        self.held_keys.contains(&code)
    }

    fn pick_ground(&self, uv: [f32; 2], aspect: f32) -> Option<Vec3> {
        let (origin, dir) = self.camera.ray(uv, aspect);
        let ps = self.active_scene();

        // Determine fallback horizontal plane Y (useful on elevated docks like S06_HarborDocks
        // where characters stand above the seabed terrain).
        let (ally_plane_y, allies_on_terrain) = {
            let mut sum_y = 0.0_f32;
            let mut count = 0usize;
            let mut on_ter = 0usize;
            for a in &ps.actors {
                if a.is_ally {
                    sum_y += a.position.y;
                    count += 1;
                    if a.on_terrain {
                        on_ter += 1;
                    }
                }
            }
            if count > 0 {
                (sum_y / count as f32, on_ter > 0)
            } else {
                (self.camera.target.y, true)
            }
        };

        if !allies_on_terrain {
            return intersect_plane_y(origin, dir, ally_plane_y);
        }

        if let Some(ter) = ps.scene.terrain.as_ref()
            && let Some(hit) = raycast_terrain(origin, dir, ter)
        {
            return Some(hit);
        }

        intersect_plane_y(origin, dir, ally_plane_y)
    }

    fn assign_party_targets(&mut self, goal: Vec3) {
        let formation = self.formation;
        let ps = self.active_scene_mut();
        let ally_indices: Vec<usize> = ps
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.is_ally)
            .map(|(i, _)| i)
            .collect();
        if ally_indices.is_empty() {
            return;
        }

        // Compute average ally position to orient the formation toward the destination.
        let mut center = Vec3::ZERO;
        for &i in &ally_indices {
            center += ps.actors[i].position;
        }
        center /= ally_indices.len() as f32;
        let mut heading = Vec3::new(goal.x - center.x, 0.0, goal.z - center.z);
        let fwd = if heading.length_squared() > 1e-4 {
            heading = heading.normalize();
            heading
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let terrain = ps.scene.terrain.as_ref();
        let count = ally_indices.len();

        for (slot, &actor_idx) in ally_indices.iter().enumerate() {
            let (rx, bz) = formation.slot_offset(slot, count);
            let mut slot_pos = goal + right * rx - fwd * bz;
            let actor = &mut ps.actors[actor_idx];
            if actor.on_terrain
                && let Some(ter) = terrain
            {
                let half = ter.size * 0.48;
                slot_pos.x = slot_pos.x.clamp(-half, half);
                slot_pos.z = slot_pos.z.clamp(-half, half);
                slot_pos.y = ter.height_at(slot_pos.x, slot_pos.z) + actor.y_offset;
            } else {
                slot_pos.y = actor.position.y;
            }
            actor.target_pos = Some(slot_pos);
        }
    }
}

fn apply_actor_transform(actor: &PlayableActor, cubes: &mut [rndr_motion::Cube]) {
    let yaw_q = Quat::from_rotation_y(actor.facing_rad);
    let bob = if actor.target_pos.is_some() {
        actor.walk_phase.sin().abs() * 0.075
    } else {
        0.0
    };
    let anchor = actor.position + Vec3::Y * bob;
    for bone in &actor.bones {
        if let Some(cube) = cubes.get_mut(bone.cube_idx) {
            cube.position = anchor + yaw_q * bone.local_pos;
            cube.rotation = yaw_q * bone.local_rot;
        }
    }
}

fn shortest_angle_delta(from: f32, to: f32) -> f32 {
    let mut d = (to - from) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn intersect_plane_y(origin: Vec3, dir: Vec3, plane_y: f32) -> Option<Vec3> {
    if dir.y.abs() < 1e-5 {
        return None;
    }
    let t = (plane_y - origin.y) / dir.y;
    if t > 0.0 && t < 400.0 {
        Some(origin + dir * t)
    } else {
        None
    }
}

fn raycast_terrain(origin: Vec3, dir: Vec3, terrain: &Terrain) -> Option<Vec3> {
    let half = terrain.size * 0.5;
    let max_t = 220.0_f32;
    let step = 0.5_f32;
    let mut prev_t = 0.0_f32;
    let mut prev_diff = origin.y - terrain.height_at(origin.x, origin.z);

    let mut t = step;
    while t <= max_t {
        let p = origin + dir * t;
        let h = terrain.height_at(p.x, p.z);
        let diff = p.y - h;
        if diff <= 0.0 && prev_diff >= 0.0 {
            let mut lo = prev_t;
            let mut hi = t;
            for _ in 0..8 {
                let mid = 0.5 * (lo + hi);
                let mp = origin + dir * mid;
                if mp.y - terrain.height_at(mp.x, mp.z) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let hit = origin + dir * (0.5 * (lo + hi));
            if hit.x.abs() <= half && hit.z.abs() <= half {
                return Some(Vec3::new(hit.x, terrain.height_at(hit.x, hit.z), hit.z));
            }
            return None;
        }
        prev_t = t;
        prev_diff = diff;
        t += step;
    }
    None
}

/// Launch an interactive native desktop window for a compiled [`Bundle`].
///
/// - If the bundle defines one or more `scene3d` declarations, opens a live playable 3D
///   tactical viewport with click-to-move party formations, camera controls, zone switching,
///   and a toggleable HUD overlay.
/// - Otherwise, if the bundle defines `screen` declarations, launches the entry desktop UI screen.
#[cfg(feature = "render")]
pub fn launch_interactive(
    bundle: Bundle,
    initial_scene: Option<&str>,
    width: u32,
    height: u32,
) -> Result<()> {
    use std::sync::Arc;

    use rndr_core::{
        Absolute, App, Border, Color, EffectSlot, Entity, IgnorePointer, Input, Label, Layout,
        LogicalSize, Schedule, Size, Time, Viewport as WindowArea, WindowConfig, set_parent,
    };
    use rndr_motion::{SharedScene, Viewport};
    use rndr_render::GpuEffects;

    const VIEWPORT_ID: u64 = 1;

    if bundle.scenes3d.is_empty() {
        let entry_name = bundle
            .apps
            .values()
            .find_map(|a| a.entry_screen.as_deref())
            .or_else(|| bundle.screens.keys().next().map(String::as_str));
        if let Some(screen_name) = entry_name
            && let Some(screen) = bundle.screens.get(screen_name)
        {
            let (app, _bindings) = screen.mount_headless()?;
            rndr_render::run(app);
            return Ok(());
        }
        bail!("no playable `scene3d` or `screen` declarations found in this `.gr` file");
    }

    let controller = PlayController::new(bundle, initial_scene)?;
    let title_text = controller.hud_title_line();
    let controls_text = controller.hud_controls_line();
    let window_title = format!("rndr-script — {}", controller.active_name());

    let shared = SharedScene::default();
    *shared.lock().unwrap() = controller.active_scene().scene.clone();

    struct PlayRuntime {
        controller: PlayController,
        shared: SharedScene,
        top_bar: Entity,
        top_label: Entity,
        bottom_bar: Entity,
        bottom_label: Entity,
    }

    fn tick_playable_runtime(world: &mut rndr_core::World) {
        let input = world.resource::<Input>().cloned().unwrap_or_default();
        let vp = world.resource::<WindowArea>().copied().unwrap_or_default();
        let dt = world
            .resource::<Time>()
            .map(|t| t.delta.as_secs_f32())
            .unwrap_or(1.0 / 60.0);
        let dt = if dt > 0.0 { dt } else { 1.0 / 60.0 };

        let update = {
            let Some(rt) = world.local_mut::<PlayRuntime>() else {
                return;
            };
            if let Err(err) = rt.controller.step(&input, [vp.width, vp.height], dt) {
                eprintln!("rndr-script runtime error: {err}");
            }
            *rt.shared.lock().unwrap() = rt.controller.active_scene().scene.clone();
            (
                rt.controller.quit_requested(),
                rt.controller.show_hud(),
                rt.controller.hud_title_line(),
                rt.controller.hud_controls_line(),
                rt.top_bar,
                rt.top_label,
                rt.bottom_bar,
                rt.bottom_label,
            )
        };

        let (quit, show_hud, title_str, controls_str, top_bar, top_label, bottom_bar, bottom_label) =
            update;
        if quit && let Some(inp) = world.resource_mut::<Input>() {
            inp.quit = true;
        }
        let bar_bg = if show_hud {
            Color::rgba(0.06, 0.08, 0.12, 0.78)
        } else {
            Color::TRANSPARENT
        };
        let border_col = if show_hud {
            Color::rgba(0.32, 0.74, 0.88, 0.45)
        } else {
            Color::TRANSPARENT
        };
        for bar in [top_bar, bottom_bar] {
            if let Some(c) = world.get_mut::<Color>(bar) {
                *c = bar_bg;
            }
            if let Some(b) = world.get_mut::<Border>(bar) {
                b.color = border_col;
            }
        }
        if let Some(lbl) = world.get_mut::<Label>(top_label) {
            lbl.text = if show_hud { title_str } else { String::new() };
        }
        if let Some(lbl) = world.get_mut::<Label>(bottom_label) {
            lbl.text = if show_hud {
                controls_str
            } else {
                String::new()
            };
        }
    }

    let mut app = App::new();
    {
        let world = app.world_mut();
        world.insert_resource(WindowConfig {
            title: window_title,
            size: LogicalSize::new(width as f32, height as f32),
            ..WindowConfig::default()
        });
        let mut effects = GpuEffects::new();
        effects.insert(VIEWPORT_ID, Viewport::new(Arc::clone(&shared)));
        world.insert_resource(effects);

        let fill = || Layout {
            width: Size::Fill,
            height: Size::Fill,
            ..Layout::column()
        };
        let root = world.spawn((fill(), Color::rgb(0.05, 0.06, 0.09)));
        let view = world.spawn((
            fill(),
            Absolute::fill(0.0),
            EffectSlot::new(VIEWPORT_ID).animated(),
        ));
        set_parent(world, view, root);

        let bar_bg = Color::rgba(0.06, 0.08, 0.12, 0.78);
        let bar_border = Border {
            color: Color::rgba(0.32, 0.74, 0.88, 0.45),
            width: 1.0,
        };

        let top_bar = world.spawn((
            Layout {
                padding: 8.0,
                width: Size::Hug,
                height: Size::Hug,
                ..Layout::row()
            },
            Absolute {
                left: Some(12.0),
                top: Some(12.0),
                right: None,
                bottom: None,
            },
            bar_bg,
            bar_border,
            IgnorePointer,
        ));
        let top_label = world.spawn((
            Layout::row(),
            Label::new(title_text).with_color(Color::rgb(0.94, 0.96, 1.0)),
            IgnorePointer,
        ));
        set_parent(world, top_label, top_bar);
        set_parent(world, top_bar, root);

        let bottom_bar = world.spawn((
            Layout {
                padding: 8.0,
                width: Size::Hug,
                height: Size::Hug,
                ..Layout::row()
            },
            Absolute {
                left: Some(12.0),
                top: None,
                right: None,
                bottom: Some(12.0),
            },
            bar_bg,
            bar_border,
            IgnorePointer,
        ));
        let bottom_label = world.spawn((
            Layout::row(),
            Label::new(controls_text).with_color(Color::rgb(0.78, 0.86, 0.94)),
            IgnorePointer,
        ));
        set_parent(world, bottom_label, bottom_bar);
        set_parent(world, bottom_bar, root);

        world.insert_local(PlayRuntime {
            controller,
            shared,
            top_bar,
            top_label,
            bottom_bar,
            bottom_label,
        });
    }

    app.add_system(Schedule::Update, tick_playable_runtime);
    rndr_render::run(app);
    Ok(())
}
