//! Unified binary glTF 2.0 (`.glb`) scene exporter for `scene3d` declarations.
//!
//! Exports an entire evaluated [`rndr_motion::Scene3d`] — including sculpted heightfield
//! terrain, tropical/alpine water, multi-species instanced vegetation, `env_kit` modular
//! architecture/splines/rocks, declarative micro-clutter, 32-part geared `place_hero`
//! characters, `place_character` / `place_asset` GLBs, and PBR primitive geometry — into
//! a single self-contained `.glb` file directly loadable by [`rndr_motion::Model::read`]
//! and standard 3D tools (Blender, Three.js, glTF viewers).

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{PI, TAU};

use anyhow::{Result, bail, ensure};
use rndr_core::Color;
use rndr_motion::glam::{Quat, Vec3};
use rndr_motion::{
    Cube, Face, PaintCanvas3d, Scene3d, Shape, Terrain, TerrainLayerPreset, VegetationField,
    VegetationLod, VegetationSpeciesKind, WaterSurface, build_species_meshes, scatter_vegetation,
};
use serde_json::{Map, Value, json};

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const EMISSIVE_STRENGTH: &str = "KHR_materials_emissive_strength";
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;
const COMPONENT_UNSIGNED_INT: u32 = 5125;
const COMPONENT_FLOAT: u32 = 5126;
const MODE_TRIANGLES: u32 = 4;

/// Embedded `.glb` model placed inside a `scene3d` snapshot.
pub struct EmbeddedGlbPlacement<'a> {
    pub name: &'a str,
    pub glb_bytes: &'a [u8],
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

#[derive(Default)]
struct RawMeshData {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Option<Vec<[f32; 4]>>,
    indices: Vec<u32>,
}

/// Incremental binary glTF 2.0 (`.glb`) scene composer.
pub struct GlbSceneBuilder {
    scene_name: String,
    bin: Vec<u8>,
    buffer_views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    samplers: Vec<Value>,
    textures: Vec<Value>,
    materials: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
    root_nodes: Vec<usize>,
    extensions_used: BTreeSet<String>,
    default_sampler: Option<usize>,
    paint_cache: BTreeMap<String, usize>,
}

impl GlbSceneBuilder {
    /// Creates an empty glTF 2.0 scene builder named `scene_name`.
    pub fn new(scene_name: impl Into<String>) -> Self {
        Self {
            scene_name: scene_name.into(),
            bin: Vec::new(),
            buffer_views: Vec::new(),
            accessors: Vec::new(),
            images: Vec::new(),
            samplers: Vec::new(),
            textures: Vec::new(),
            materials: Vec::new(),
            meshes: Vec::new(),
            nodes: Vec::new(),
            root_nodes: Vec::new(),
            extensions_used: BTreeSet::new(),
            default_sampler: None,
            paint_cache: BTreeMap::new(),
        }
    }

    /// Exports an entire evaluated `Scene3d` together with its mounted `env_kit`
    /// and placed `character`/`asset` GLBs into a single binary `.glb`.
    pub fn export_scene(
        scene_name: &str,
        scene: &Scene3d,
        embedded_glbs: &[EmbeddedGlbPlacement<'_>],
    ) -> Result<Vec<u8>> {
        let mut builder = Self::new(scene_name);
        builder.add_scene_cubes(&scene.cubes)?;
        if let Some(terrain) = scene.terrain.as_ref() {
            builder.add_terrain(terrain, scene.water.as_ref());
            if let Some(veg) = scene.vegetation.as_ref()
                && veg.is_active()
            {
                builder.add_vegetation(terrain, veg);
            }
        }
        if let Some(water) = scene.water.as_ref()
            && water.is_active()
        {
            builder.add_water(water);
        }
        for item in embedded_glbs {
            builder.merge_glb(
                item.name,
                item.glb_bytes,
                item.translation,
                item.rotation,
                item.scale,
            )?;
        }
        builder.finish()
    }

    fn ensure_default_sampler(&mut self) -> usize {
        if let Some(idx) = self.default_sampler {
            return idx;
        }
        let idx = self.samplers.len();
        self.samplers.push(json!({
            "magFilter": 9729,
            "minFilter": 9987,
            "wrapS": 10497,
            "wrapT": 10497,
        }));
        self.default_sampler = Some(idx);
        idx
    }

    fn push_view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let mut view = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
        });
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        let idx = self.buffer_views.len();
        self.buffer_views.push(view);
        idx
    }

    fn push_png_texture(&mut self, rgba: &[u8], width: u32, height: u32) -> usize {
        let png_bytes = encode_rgba_png(rgba, width, height).expect("a png fits in memory");
        let view_idx = self.push_view(&png_bytes, None);
        let image_idx = self.images.len();
        self.images.push(json!({
            "bufferView": view_idx,
            "mimeType": "image/png",
        }));
        let sampler_idx = self.ensure_default_sampler();
        let tex_idx = self.textures.len();
        self.textures.push(json!({
            "sampler": sampler_idx,
            "source": image_idx,
        }));
        tex_idx
    }

    fn add_mesh_and_node(
        &mut self,
        name: &str,
        data: &RawMeshData,
        material_idx: usize,
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
    ) {
        if data.positions.is_empty() || data.indices.len() < 3 {
            return;
        }
        let vert_count = data.positions.len();
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        let mut pos_bytes = Vec::with_capacity(vert_count * 12);
        for p in &data.positions {
            for (axis, &raw) in p.iter().enumerate() {
                let v = canon_f32(raw);
                if v < min_p[axis] {
                    min_p[axis] = v;
                }
                if v > max_p[axis] {
                    max_p[axis] = v;
                }
                pos_bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let pos_view = self.push_view(&pos_bytes, Some(TARGET_ARRAY_BUFFER));
        let pos_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": pos_view,
            "componentType": COMPONENT_FLOAT,
            "count": vert_count,
            "type": "VEC3",
            "min": [canon_f32(min_p[0]), canon_f32(min_p[1]), canon_f32(min_p[2])],
            "max": [canon_f32(max_p[0]), canon_f32(max_p[1]), canon_f32(max_p[2])],
        }));

        let mut norm_bytes = Vec::with_capacity(vert_count * 12);
        for n in &data.normals {
            for &c in n {
                norm_bytes.extend_from_slice(&canon_f32(c).to_le_bytes());
            }
        }
        let norm_view = self.push_view(&norm_bytes, Some(TARGET_ARRAY_BUFFER));
        let norm_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": norm_view,
            "componentType": COMPONENT_FLOAT,
            "count": vert_count,
            "type": "VEC3",
        }));

        let mut uv_bytes = Vec::with_capacity(vert_count * 8);
        for uv in &data.uvs {
            for &c in uv {
                uv_bytes.extend_from_slice(&canon_f32(c).to_le_bytes());
            }
        }
        let uv_view = self.push_view(&uv_bytes, Some(TARGET_ARRAY_BUFFER));
        let uv_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": uv_view,
            "componentType": COMPONENT_FLOAT,
            "count": vert_count,
            "type": "VEC2",
        }));

        let mut attrs = Map::new();
        attrs.insert("POSITION".into(), json!(pos_acc));
        attrs.insert("NORMAL".into(), json!(norm_acc));
        attrs.insert("TEXCOORD_0".into(), json!(uv_acc));

        if let Some(colors) = &data.colors
            && colors.len() == vert_count
        {
            let mut col_bytes = Vec::with_capacity(vert_count * 16);
            for col in colors {
                for &c in col {
                    col_bytes.extend_from_slice(&canon_f32(c).to_le_bytes());
                }
            }
            let col_view = self.push_view(&col_bytes, Some(TARGET_ARRAY_BUFFER));
            let col_acc = self.accessors.len();
            self.accessors.push(json!({
                "bufferView": col_view,
                "componentType": COMPONENT_FLOAT,
                "count": vert_count,
                "type": "VEC4",
            }));
            attrs.insert("COLOR_0".into(), json!(col_acc));
        }

        let mut idx_bytes = Vec::with_capacity(data.indices.len() * 4);
        for &i in &data.indices {
            idx_bytes.extend_from_slice(&i.to_le_bytes());
        }
        let idx_view = self.push_view(&idx_bytes, Some(TARGET_ELEMENT_ARRAY_BUFFER));
        let idx_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": idx_view,
            "componentType": COMPONENT_UNSIGNED_INT,
            "count": data.indices.len(),
            "type": "SCALAR",
        }));

        let mesh_idx = self.meshes.len();
        self.meshes.push(json!({
            "name": name,
            "primitives": [{
                "attributes": Value::Object(attrs),
                "indices": idx_acc,
                "material": material_idx,
                "mode": MODE_TRIANGLES,
            }],
        }));

        let mut node = json!({
            "name": name,
            "mesh": mesh_idx,
        });
        if translation.length_squared() > 1e-10 {
            node["translation"] = json!([
                canon_f32(translation.x),
                canon_f32(translation.y),
                canon_f32(translation.z)
            ]);
        }
        let q = rotation.normalize();
        if (q.w - 1.0).abs() > 1e-6 || q.xyz().length_squared() > 1e-10 {
            node["rotation"] = json!([
                canon_f32(q.x),
                canon_f32(q.y),
                canon_f32(q.z),
                canon_f32(q.w)
            ]);
        }
        if (scale - Vec3::ONE).length_squared() > 1e-10 {
            node["scale"] = json!([canon_f32(scale.x), canon_f32(scale.y), canon_f32(scale.z)]);
        }
        let node_idx = self.nodes.len();
        self.nodes.push(node);
        self.root_nodes.push(node_idx);
    }

    fn material_for_cube(&mut self, cube: &Cube, double_sided: bool) -> usize {
        let paint = cube
            .surface_paint
            .get(&Face::Front)
            .or_else(|| cube.surface_paint.values().next());
        self.material_for_face(cube, paint, double_sided)
    }

    /// The faces of a box that share a texture, as one mesh each.
    fn add_painted_box(&mut self, name: &str, cube: &Cube, whole: &RawMeshData) {
        // As `build_unit_box` lists them.
        const ORDER: [Face; 6] = [
            Face::Front,
            Face::Back,
            Face::Right,
            Face::Left,
            Face::Top,
            Face::Bottom,
        ];
        let of = |face: Face| cube.surface_paint.get(&face).map(std::sync::Arc::as_ptr);
        let mut done = BTreeSet::new();
        for (first, paint) in ORDER
            .map(|face| cube.surface_paint.get(&face))
            .into_iter()
            .enumerate()
        {
            if done.contains(&first) {
                continue;
            }
            let mut part = RawMeshData::default();
            for (at, face) in ORDER.into_iter().enumerate().skip(first) {
                if of(face) != paint.map(std::sync::Arc::as_ptr) {
                    continue;
                }
                done.insert(at);
                let base = part.positions.len() as u32;
                let corners = at * 4..at * 4 + 4;
                part.positions.extend(&whole.positions[corners.clone()]);
                part.normals.extend(&whole.normals[corners.clone()]);
                part.uvs.extend(&whole.uvs[corners]);
                part.indices
                    .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
            }
            let mat = self.material_for_face(cube, paint, false);
            self.add_mesh_and_node(
                &format!("{name}_{first}"),
                &part,
                mat,
                cube.position,
                cube.rotation,
                cube.scale,
            );
        }
    }

    fn material_for_face(
        &mut self,
        cube: &Cube,
        paint: Option<&std::sync::Arc<PaintCanvas3d>>,
        double_sided: bool,
    ) -> usize {
        if let Some(paint) = paint {
            let look = &cube.look;
            let key = format!(
                "{:?}/{:.3}/{:.3}/{:.3}/{:?}",
                std::sync::Arc::as_ptr(paint),
                look.glow,
                look.opacity,
                look.clearcoat,
                cube.color
            );
            if let Some(&existing) = self.paint_cache.get(&key) {
                return existing;
            }
            let mat_idx = self.material_from_paint(paint, cube, double_sided);
            self.paint_cache.insert(key, mat_idx);
            return mat_idx;
        }

        let roughness = cube
            .look
            .roughness
            .unwrap_or_else(|| (1.0 - cube.look.shine).clamp(0.08, 0.96))
            .clamp(0.04, 1.0);
        let metallic = cube.look.metallic.clamp(0.0, 1.0);
        let alpha = (cube.color.a * cube.look.opacity).clamp(0.0, 1.0);
        let mut pbr = json!({
            "baseColorFactor": [
                canon_f32(srgb_to_linear(cube.color.r)),
                canon_f32(srgb_to_linear(cube.color.g)),
                canon_f32(srgb_to_linear(cube.color.b)),
                canon_f32(alpha),
            ],
            "metallicFactor": canon_f32(metallic),
            "roughnessFactor": canon_f32(roughness),
        });
        let _ = &mut pbr;

        let mut mat = json!({
            "pbrMetallicRoughness": pbr,
            "doubleSided": double_sided,
        });
        if alpha < 0.995 {
            mat["alphaMode"] = json!("BLEND");
        }
        if cube.look.glow > 0.01 {
            let g = cube.look.glow.clamp(0.0, 1.0);
            mat["emissiveFactor"] = json!([
                canon_f32(srgb_to_linear(cube.color.r) * g),
                canon_f32(srgb_to_linear(cube.color.g) * g),
                canon_f32(srgb_to_linear(cube.color.b) * g),
            ]);
            if cube.look.glow > 1.0 {
                self.extensions_used.insert(EMISSIVE_STRENGTH.to_string());
                mat["extensions"][EMISSIVE_STRENGTH] =
                    json!({ "emissiveStrength": canon_f32(cube.look.glow) });
            }
        }
        if cube.look.clearcoat > 0.01 {
            self.extensions_used
                .insert("KHR_materials_clearcoat".to_string());
            mat["extensions"]["KHR_materials_clearcoat"] = json!({
                "clearcoatFactor": canon_f32(cube.look.clearcoat.clamp(0.0, 1.0)),
                "clearcoatRoughnessFactor": 0.12,
            });
        }
        let idx = self.materials.len();
        self.materials.push(mat);
        idx
    }

    fn material_from_paint(
        &mut self,
        paint: &PaintCanvas3d,
        cube: &Cube,
        double_sided: bool,
    ) -> usize {
        let w = paint.width();
        let h = paint.height();
        // glTF has no colour behind a texture, so what shows through goes into it.
        let mut albedo = paint.albedo_rgba8().to_vec();
        let behind = [cube.color.r, cube.color.g, cube.color.b];
        for texel in albedo.as_chunks_mut::<4>().0 {
            let much = f32::from(texel[3]) / 255.0;
            for (side, under) in texel[..3].iter_mut().zip(behind) {
                *side = (f32::from(*side) * much + under * 255.0 * (1.0 - much)).round() as u8;
            }
            texel[3] = 255;
        }
        let albedo_tex = self.push_png_texture(&albedo, w, h);
        let normal_tex = self.push_png_texture(&paint.bake_normal_map(), w, h);
        let mr_tex = self.push_png_texture(paint.metallic_roughness_rgba8(), w, h);
        let alpha = cube.look.opacity.clamp(0.0, 1.0);
        let mut mat = json!({
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, canon_f32(alpha)],
                "baseColorTexture": { "index": albedo_tex },
                "metallicFactor": 1.0,
                "roughnessFactor": 1.0,
                "metallicRoughnessTexture": { "index": mr_tex },
            },
            // The engine's slopes go down the picture, and those of glTF go up.
            "normalTexture": { "index": normal_tex, "scale": 1.0 },
            "doubleSided": double_sided,
        });
        if cube.look.glow > 0.01 {
            self.extensions_used.insert(EMISSIVE_STRENGTH.to_string());
            mat["emissiveFactor"] = json!([1.0, 1.0, 1.0]);
            mat["emissiveTexture"] = json!({ "index": albedo_tex });
            mat["extensions"][EMISSIVE_STRENGTH] =
                json!({ "emissiveStrength": canon_f32(cube.look.glow) });
        }
        if alpha < 0.995 {
            mat["alphaMode"] = json!("BLEND");
        }
        if cube.look.clearcoat > 0.01 {
            self.extensions_used
                .insert("KHR_materials_clearcoat".to_string());
            mat["extensions"]["KHR_materials_clearcoat"] = json!({
                "clearcoatFactor": canon_f32(cube.look.clearcoat.clamp(0.0, 1.0)),
                "clearcoatRoughnessFactor": 0.12,
            });
        }
        let idx = self.materials.len();
        self.materials.push(mat);
        idx
    }

    fn add_scene_cubes(&mut self, cubes: &[Cube]) -> Result<()> {
        let unit_box = build_unit_box();
        let unit_sphere = build_unit_sphere(20, 14);
        let unit_cylinder = build_unit_cylinder(20);
        let unit_plane = build_unit_plane();

        for (idx, cube) in cubes.iter().enumerate() {
            if matches!(cube.shape, Shape::Bone) {
                continue;
            }
            if cube.scale.x.abs() < 1e-6 || cube.scale.y.abs() < 1e-6 || cube.scale.z.abs() < 1e-6 {
                continue;
            }
            match &cube.shape {
                Shape::Cube
                    if !cube.surface_paint.is_empty()
                        && Face::ALL.iter().any(|face| {
                            let of =
                                |face| cube.surface_paint.get(face).map(std::sync::Arc::as_ptr);
                            of(face) != of(&Face::Front)
                        }) =>
                {
                    self.add_painted_box(&format!("Cube_{idx}"), cube, &unit_box);
                }
                Shape::Cube => {
                    let mat = self.material_for_cube(cube, false);
                    self.add_mesh_and_node(
                        &format!("Cube_{idx}"),
                        &unit_box,
                        mat,
                        cube.position,
                        cube.rotation,
                        cube.scale,
                    );
                }
                Shape::Sphere => {
                    let mat = self.material_for_cube(cube, false);
                    self.add_mesh_and_node(
                        &format!("Sphere_{idx}"),
                        &unit_sphere,
                        mat,
                        cube.position,
                        cube.rotation,
                        cube.scale,
                    );
                }
                Shape::Cylinder => {
                    let mat = self.material_for_cube(cube, false);
                    self.add_mesh_and_node(
                        &format!("Cylinder_{idx}"),
                        &unit_cylinder,
                        mat,
                        cube.position,
                        cube.rotation,
                        cube.scale,
                    );
                }
                Shape::Plane => {
                    let mat = self.material_for_cube(cube, true);
                    self.add_mesh_and_node(
                        &format!("Plane_{idx}"),
                        &unit_plane,
                        mat,
                        cube.position,
                        cube.rotation,
                        cube.scale,
                    );
                }
                Shape::Made(form) => {
                    let glb = form.to_glb(&format!("Form_{idx}"), cube.color, cube.look);
                    let first = self.meshes.len();
                    self.merge_glb(
                        &format!("Form_{idx}"),
                        &glb,
                        cube.position,
                        cube.rotation,
                        cube.scale,
                    )?;
                    if !cube.surface_paint.is_empty() {
                        let mat = self.material_for_cube(cube, false);
                        for mesh in &mut self.meshes[first..] {
                            let parts = mesh["primitives"].as_array_mut();
                            for part in parts.into_iter().flatten() {
                                if part["attributes"].get("TEXCOORD_0").is_some() {
                                    part["material"] = json!(mat);
                                }
                            }
                        }
                    }
                }
                Shape::Bone => {}
            }
        }
        Ok(())
    }

    fn add_terrain(&mut self, terrain: &Terrain, water: Option<&WaterSurface>) {
        let res = terrain.resolution.clamp(4, 160) as usize;
        let half = terrain.size * 0.5;
        let step = terrain.size / (res - 1) as f32;
        let vert_count = res * res;

        let mut positions = Vec::with_capacity(vert_count);
        let mut normals = Vec::with_capacity(vert_count);
        let mut uvs = Vec::with_capacity(vert_count);
        let mut colors = Vec::with_capacity(vert_count);

        let layer_colors: [[f32; 3]; 4] = if let Some(mats) = terrain.materials.as_ref() {
            [
                terrain_layer_linear_color(mats.layers[0].preset),
                terrain_layer_linear_color(mats.layers[1].preset),
                terrain_layer_linear_color(mats.layers[2].preset),
                terrain_layer_linear_color(mats.layers[3].preset),
            ]
        } else {
            [
                [0.14, 0.24, 0.09],
                [0.36, 0.30, 0.20],
                [0.24, 0.23, 0.21],
                [0.44, 0.37, 0.25],
            ]
        };

        for iz in 0..res {
            let v = iz as f32 / (res - 1) as f32;
            let z = -half + iz as f32 * step;
            for ix in 0..res {
                let u = ix as f32 / (res - 1) as f32;
                let x = -half + ix as f32 * step;
                let y = terrain.height_at(x, z);
                let n = terrain.normal_at(x, z);

                positions.push([x, y, z]);
                normals.push([n.x, n.y, n.z]);
                uvs.push([u, v]);

                let mut rgb = if let Some(mats) = terrain.materials.as_ref() {
                    let w = mats.splat.sample_weights(u, v);
                    let sum = (w[0] + w[1] + w[2] + w[3]).max(1e-5);
                    let wn = [w[0] / sum, w[1] / sum, w[2] / sum, w[3] / sum];
                    [
                        wn[0] * layer_colors[0][0]
                            + wn[1] * layer_colors[1][0]
                            + wn[2] * layer_colors[2][0]
                            + wn[3] * layer_colors[3][0],
                        wn[0] * layer_colors[0][1]
                            + wn[1] * layer_colors[1][1]
                            + wn[2] * layer_colors[2][1]
                            + wn[3] * layer_colors[3][1],
                        wn[0] * layer_colors[0][2]
                            + wn[1] * layer_colors[1][2]
                            + wn[2] * layer_colors[2][2]
                            + wn[3] * layer_colors[3][2],
                    ]
                } else {
                    let sw = terrain.splat_weights(y, n);
                    [
                        sw[0] * layer_colors[0][0]
                            + sw[1] * layer_colors[1][0]
                            + sw[2] * layer_colors[2][0],
                        sw[0] * layer_colors[0][1]
                            + sw[1] * layer_colors[1][1]
                            + sw[2] * layer_colors[2][1],
                        sw[0] * layer_colors[0][2]
                            + sw[1] * layer_colors[1][2]
                            + sw[2] * layer_colors[2][2],
                    ]
                };

                // Darken shoreline sand along the water's wet band.
                if let Some(w) = water
                    && w.is_active()
                    && y <= w.level + w.wet_band_height
                {
                    let wet = ((w.level + w.wet_band_height - y) / w.wet_band_height.max(0.05))
                        .clamp(0.0, 1.0);
                    let mul = 1.0 - 0.35 * wet;
                    rgb = [rgb[0] * mul, rgb[1] * mul, rgb[2] * mul];
                }
                colors.push([rgb[0], rgb[1], rgb[2], 1.0]);
            }
        }

        let mut indices = Vec::with_capacity((res - 1) * (res - 1) * 6);
        for iz in 0..(res - 1) {
            for ix in 0..(res - 1) {
                let a = (iz * res + ix) as u32;
                let b = a + 1;
                let c = ((iz + 1) * res + ix) as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        let mat_idx = self.materials.len();
        self.materials.push(json!({
            "name": "Terrain",
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.88,
            },
            "doubleSided": false,
        }));

        self.add_mesh_and_node(
            "Terrain",
            &RawMeshData {
                positions,
                normals,
                uvs,
                colors: Some(colors),
                indices,
            },
            mat_idx,
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }

    fn add_water(&mut self, water: &WaterSurface) {
        let min_x = water.bounds_min[0];
        let min_z = water.bounds_min[1];
        let max_x = water.bounds_max[0];
        let max_z = water.bounds_max[1];
        if max_x <= min_x || max_z <= min_z {
            return;
        }
        let segs = 16usize;
        let mut positions = Vec::with_capacity((segs + 1) * (segs + 1));
        let mut normals = Vec::with_capacity((segs + 1) * (segs + 1));
        let mut uvs = Vec::with_capacity((segs + 1) * (segs + 1));
        for iz in 0..=segs {
            let v = iz as f32 / segs as f32;
            let z = min_z + (max_z - min_z) * v;
            for ix in 0..=segs {
                let u = ix as f32 / segs as f32;
                let x = min_x + (max_x - min_x) * u;
                positions.push([x, water.level, z]);
                normals.push([0.0, 1.0, 0.0]);
                uvs.push([u, v]);
            }
        }
        let mut indices = Vec::with_capacity(segs * segs * 6);
        for iz in 0..segs {
            for ix in 0..segs {
                let a = (iz * (segs + 1) + ix) as u32;
                let b = a + 1;
                let c = ((iz + 1) * (segs + 1) + ix) as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        let shallow = water.shallow_color;
        let deep = water.deep_color;
        let r = shallow[0] * 0.55 + deep[0] * 0.45;
        let g = shallow[1] * 0.55 + deep[1] * 0.45;
        let b = shallow[2] * 0.55 + deep[2] * 0.45;

        let mat_idx = self.materials.len();
        self.materials.push(json!({
            "name": "WaterSurface",
            "pbrMetallicRoughness": {
                "baseColorFactor": [canon_f32(r), canon_f32(g), canon_f32(b), 0.72],
                "metallicFactor": 0.05,
                "roughnessFactor": 0.08,
            },
            "alphaMode": "BLEND",
            "doubleSided": true,
        }));

        self.add_mesh_and_node(
            "WaterSurface",
            &RawMeshData {
                positions,
                normals,
                uvs,
                colors: None,
                indices,
            },
            mat_idx,
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }

    fn add_vegetation(&mut self, terrain: &Terrain, veg: &VegetationField) {
        let chunks = scatter_vegetation(terrain, veg);
        if chunks.is_empty() {
            return;
        }
        let lib = build_species_meshes();

        // Batch scattered instances by species kind, keeping exported scene GLBs compact.
        const MAX_INSTANCES_PER_KIND: usize = 650;
        struct VegExportInstance {
            kind: VegetationSpeciesKind,
            pos_scale: [f32; 4],
            norm_yaw: [f32; 4],
            tint: [f32; 4],
        }
        let mut by_kind: BTreeMap<usize, Vec<VegExportInstance>> = BTreeMap::new();
        for chunk in &chunks {
            for batch in &chunk.batches {
                let list = by_kind.entry(batch.kind.index()).or_default();
                for inst in &batch.instances {
                    if list.len() >= MAX_INSTANCES_PER_KIND {
                        break;
                    }
                    list.push(VegExportInstance {
                        kind: batch.kind,
                        pos_scale: inst.position_scale,
                        norm_yaw: inst.normal_yaw,
                        tint: inst.color_tint_trans,
                    });
                }
            }
        }

        for (kind_idx, instances) in by_kind {
            if instances.is_empty() {
                continue;
            }
            let kind = instances[0].kind;
            let lod = match kind {
                VegetationSpeciesKind::Tree | VegetationSpeciesKind::Shrub => VegetationLod::Lod0,
                _ => VegetationLod::Lod1,
            };
            let smesh = lib.get(kind, lod);
            if smesh.vertices.is_empty() || smesh.indices.is_empty() {
                continue;
            }

            let mut data = RawMeshData {
                positions: Vec::with_capacity(smesh.vertices.len() * instances.len()),
                normals: Vec::with_capacity(smesh.vertices.len() * instances.len()),
                uvs: Vec::with_capacity(smesh.vertices.len() * instances.len()),
                colors: Some(Vec::with_capacity(smesh.vertices.len() * instances.len())),
                indices: Vec::with_capacity(smesh.indices.len() * instances.len()),
            };

            for inst in instances {
                let pos_scale = inst.pos_scale;
                let norm_yaw = inst.norm_yaw;
                let tint = inst.tint;
                let base_vert = data.positions.len() as u32;
                let world_pos = Vec3::new(pos_scale[0], pos_scale[1], pos_scale[2]);
                let scale = pos_scale[3].max(0.05);
                let up = Vec3::new(norm_yaw[0], norm_yaw[1], norm_yaw[2]).normalize_or(Vec3::Y);
                let tilt =
                    Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(up, 0.35).normalize_or(Vec3::Y));
                let rot = tilt * Quat::from_rotation_y(norm_yaw[3]);

                for v in &smesh.vertices {
                    let lp = Vec3::from_array(v.position) * scale;
                    let wp = world_pos + rot * lp;
                    let wn = (rot * Vec3::from_array(v.normal)).normalize_or(Vec3::Y);
                    data.positions.push(wp.to_array());
                    data.normals.push(wn.to_array());
                    data.uvs.push(v.uv);

                    // Bark/wood vertices carry authored color directly (`meta[1] <= 0.01`);
                    // foliage vertices modulate with the per-instance biome tint.
                    let col = if v.meta[1] <= 0.01 {
                        [v.color[0], v.color[1], v.color[2], 1.0]
                    } else {
                        [
                            (v.color[0] * tint[0]).clamp(0.0, 1.0),
                            (v.color[1] * tint[1]).clamp(0.0, 1.0),
                            (v.color[2] * tint[2]).clamp(0.0, 1.0),
                            1.0,
                        ]
                    };
                    data.colors.as_mut().unwrap().push(col);
                }
                for &idx in &smesh.indices {
                    data.indices.push(base_vert + idx);
                }
            }

            let mat_idx = self.materials.len();
            self.materials.push(json!({
                "name": format!("Vegetation_{kind_idx}"),
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.78,
                },
                "doubleSided": true,
            }));
            self.add_mesh_and_node(
                &format!("Vegetation_{kind_idx}"),
                &data,
                mat_idx,
                Vec3::ZERO,
                Quat::IDENTITY,
                Vec3::ONE,
            );
        }
    }

    /// Merges an existing binary glTF 2.0 (`.glb`) asset into this scene under a world
    /// transform wrapper node, preserving all meshes, materials, PBR textures, and extensions.
    pub fn merge_glb(
        &mut self,
        name: &str,
        glb_bytes: &[u8],
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
    ) -> Result<()> {
        let (src_root, src_bin) = parse_glb(glb_bytes)?;

        // Merge any material extensions declared by the source GLB.
        if let Some(exts) = src_root.get("extensionsUsed").and_then(Value::as_array) {
            for ext in exts.iter().filter_map(Value::as_str) {
                if ext.starts_with("KHR_materials_") {
                    self.extensions_used.insert(ext.to_string());
                }
            }
        }

        // Append the source BIN chunk (4-byte aligned) and record all index bases.
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let bin_base = self.bin.len();
        self.bin.extend_from_slice(src_bin);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);

        let bv_base = self.buffer_views.len();
        let acc_base = self.accessors.len();
        let img_base = self.images.len();
        let samp_base = self.samplers.len();
        let tex_base = self.textures.len();
        let mat_base = self.materials.len();
        let mesh_base = self.meshes.len();
        let node_base = self.nodes.len();

        if let Some(bvs) = src_root.get("bufferViews").and_then(Value::as_array) {
            for bv in bvs {
                let mut cloned = bv.clone();
                if let Some(obj) = cloned.as_object_mut() {
                    obj.insert("buffer".into(), json!(0));
                    let off = obj.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
                    obj.insert("byteOffset".into(), json!(bin_base + off));
                }
                self.buffer_views.push(cloned);
            }
        }

        if let Some(accs) = src_root.get("accessors").and_then(Value::as_array) {
            for acc in accs {
                let mut cloned = acc.clone();
                if let Some(obj) = cloned.as_object_mut() {
                    rebase_index(obj, "bufferView", bv_base);
                    if let Some(sparse) = obj.get_mut("sparse").and_then(Value::as_object_mut) {
                        if let Some(indices) =
                            sparse.get_mut("indices").and_then(Value::as_object_mut)
                        {
                            rebase_index(indices, "bufferView", bv_base);
                        }
                        if let Some(values) =
                            sparse.get_mut("values").and_then(Value::as_object_mut)
                        {
                            rebase_index(values, "bufferView", bv_base);
                        }
                    }
                }
                self.accessors.push(cloned);
            }
        }

        if let Some(imgs) = src_root.get("images").and_then(Value::as_array) {
            for img in imgs {
                let mut cloned = img.clone();
                if let Some(obj) = cloned.as_object_mut() {
                    rebase_index(obj, "bufferView", bv_base);
                }
                self.images.push(cloned);
            }
        }

        if let Some(samps) = src_root.get("samplers").and_then(Value::as_array) {
            self.samplers.extend(samps.iter().cloned());
        }

        if let Some(texs) = src_root.get("textures").and_then(Value::as_array) {
            for tex in texs {
                let mut cloned = tex.clone();
                if let Some(obj) = cloned.as_object_mut() {
                    rebase_index(obj, "source", img_base);
                    rebase_index(obj, "sampler", samp_base);
                }
                self.textures.push(cloned);
            }
        }

        if let Some(mats) = src_root.get("materials").and_then(Value::as_array) {
            for mat in mats {
                let mut cloned = mat.clone();
                rebase_material_textures(&mut cloned, tex_base);
                self.materials.push(cloned);
            }
        }

        if let Some(meshes) = src_root.get("meshes").and_then(Value::as_array) {
            for mesh in meshes {
                let mut cloned = mesh.clone();
                if let Some(prims) = cloned.get_mut("primitives").and_then(Value::as_array_mut) {
                    for prim in prims {
                        if let Some(pobj) = prim.as_object_mut() {
                            rebase_index(pobj, "indices", acc_base);
                            rebase_index(pobj, "material", mat_base);
                            if let Some(attrs) =
                                pobj.get_mut("attributes").and_then(Value::as_object_mut)
                            {
                                // Strip skinning attributes for static scene snapshot portability.
                                attrs.remove("JOINTS_0");
                                attrs.remove("WEIGHTS_0");
                                attrs.remove("JOINTS_1");
                                attrs.remove("WEIGHTS_1");
                                for val in attrs.values_mut() {
                                    if let Some(idx) = val.as_u64() {
                                        *val = json!(acc_base + idx as usize);
                                    }
                                }
                            }
                            // Strip morph targets when skinning is stripped to keep snapshot static.
                            pobj.remove("targets");
                        }
                    }
                }
                self.meshes.push(cloned);
            }
        }

        let src_nodes = src_root
            .get("nodes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if src_nodes.is_empty() {
            return Ok(());
        }

        let mut is_child = vec![false; src_nodes.len()];
        for n in &src_nodes {
            if let Some(children) = n.get("children").and_then(Value::as_array) {
                for c in children.iter().filter_map(Value::as_u64) {
                    if (c as usize) < is_child.len() {
                        is_child[c as usize] = true;
                    }
                }
            }
        }

        for n in &src_nodes {
            let mut cloned = n.clone();
            if let Some(obj) = cloned.as_object_mut() {
                rebase_index(obj, "mesh", mesh_base);
                obj.remove("skin");
                if let Some(children) = obj.get_mut("children").and_then(Value::as_array_mut) {
                    for c in children {
                        if let Some(idx) = c.as_u64() {
                            *c = json!(node_base + idx as usize);
                        }
                    }
                }
            }
            self.nodes.push(cloned);
        }

        // Determine source root nodes from default scene, falling back to non-child nodes.
        let src_scene_idx = src_root.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
        let child_roots: Vec<usize> = src_root
            .get("scenes")
            .and_then(Value::as_array)
            .and_then(|scenes| scenes.get(src_scene_idx))
            .and_then(|sc| sc.get("nodes"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_u64)
                    .map(|i| node_base + i as usize)
                    .collect()
            })
            .filter(|v: &Vec<usize>| !v.is_empty())
            .unwrap_or_else(|| {
                is_child
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &child)| (!child).then_some(node_base + i))
                    .collect()
            });

        if !child_roots.is_empty() {
            let q = rotation.normalize();
            let mut wrapper = json!({
                "name": name,
                "children": child_roots,
            });
            if translation.length_squared() > 1e-10 {
                wrapper["translation"] = json!([
                    canon_f32(translation.x),
                    canon_f32(translation.y),
                    canon_f32(translation.z)
                ]);
            }
            if (q.w - 1.0).abs() > 1e-6 || q.xyz().length_squared() > 1e-10 {
                wrapper["rotation"] = json!([
                    canon_f32(q.x),
                    canon_f32(q.y),
                    canon_f32(q.z),
                    canon_f32(q.w)
                ]);
            }
            if (scale - Vec3::ONE).length_squared() > 1e-10 {
                wrapper["scale"] =
                    json!([canon_f32(scale.x), canon_f32(scale.y), canon_f32(scale.z)]);
            }
            let wrapper_idx = self.nodes.len();
            self.nodes.push(wrapper);
            self.root_nodes.push(wrapper_idx);
        }

        Ok(())
    }

    /// Packs the accumulated scene into a 4-byte-aligned binary glTF 2.0 (`.glb`) buffer.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        ensure!(
            !self.meshes.is_empty(),
            "scene '{}' contains no exportable 3D mesh geometry",
            self.scene_name
        );

        self.bin.resize(self.bin.len().next_multiple_of(4), 0);

        let mut root = json!({
            "asset": {
                "version": "2.0",
                "generator": concat!("rndr-script ", env!("CARGO_PKG_VERSION")),
            },
            "scene": 0,
            "scenes": [{
                "name": self.scene_name,
                "nodes": self.root_nodes,
            }],
            "nodes": self.nodes,
            "meshes": self.meshes,
            "materials": self.materials,
            "accessors": self.accessors,
            "bufferViews": self.buffer_views,
            "buffers": [{
                "byteLength": self.bin.len(),
            }],
        });
        if !self.textures.is_empty() {
            root["textures"] = Value::Array(self.textures);
        }
        if !self.images.is_empty() {
            root["images"] = Value::Array(self.images);
        }
        if !self.samplers.is_empty() {
            root["samplers"] = Value::Array(self.samplers);
        }
        if !self.extensions_used.is_empty() {
            root["extensionsUsed"] = json!(self.extensions_used.into_iter().collect::<Vec<_>>());
        }

        write_glb(&root, &self.bin)
    }
}

/// A copy of `glb` whose materials shine with their own colours.
pub fn with_emission(glb: &[u8], glow: f32) -> Result<Vec<u8>> {
    let (mut root, bin) = parse_glb(glb)?;
    for material in root["materials"].as_array_mut().into_iter().flatten() {
        let pbr = &material["pbrMetallicRoughness"];
        let texture = pbr.get("baseColorTexture").cloned();
        let color = pbr.get("baseColorFactor").and_then(Value::as_array);
        let color: Vec<Value> = match color {
            Some(color) => color.iter().take(3).cloned().collect(),
            None => vec![json!(1.0); 3],
        };
        material["emissiveFactor"] = Value::Array(color);
        if let Some(texture) = texture {
            material["emissiveTexture"] = texture;
        }
        material["extensions"][EMISSIVE_STRENGTH] = json!({ "emissiveStrength": canon_f32(glow) });
    }
    let used = &mut root["extensionsUsed"];
    if !used.is_array() {
        *used = json!([]);
    }
    if let Some(used) = used.as_array_mut()
        && !used.iter().any(|name| name == EMISSIVE_STRENGTH)
    {
        used.push(json!(EMISSIVE_STRENGTH));
    }
    write_glb(&root, bin)
}

fn write_glb(root: &Value, bin: &[u8]) -> Result<Vec<u8>> {
    let mut json_bytes = serde_json::to_vec(root)?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let bin_len = bin.len().next_multiple_of(4);
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_len;
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_len as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(bin);
    out.resize(total_len, 0);
    Ok(out)
}

fn parse_glb(bytes: &[u8]) -> Result<(Value, &[u8])> {
    if bytes.len() < 20 {
        bail!("GLB payload too short ({} bytes)", bytes.len());
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    ensure!(magic == GLB_MAGIC, "invalid GLB magic header");
    ensure!(version == GLB_VERSION, "unsupported GLB version {version}");

    let mut cursor = 12usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: &[u8] = &[];
    while cursor + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        let kind = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap());
        cursor += 8;
        if cursor + len > bytes.len() {
            bail!("truncated GLB chunk");
        }
        let slice = &bytes[cursor..cursor + len];
        match kind {
            CHUNK_JSON => json_chunk = Some(slice),
            CHUNK_BIN => bin_chunk = slice,
            _ => {}
        }
        cursor += len;
    }
    let raw_json = json_chunk.ok_or_else(|| anyhow::anyhow!("GLB missing JSON chunk"))?;
    let root: Value = serde_json::from_slice(raw_json)?;
    Ok((root, bin_chunk))
}

fn rebase_index(obj: &mut Map<String, Value>, key: &str, base: usize) {
    if let Some(val) = obj.get_mut(key)
        && let Some(idx) = val.as_u64()
    {
        *val = json!(base + idx as usize);
    }
}

fn rebase_material_textures(val: &mut Value, tex_base: usize) {
    match val {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if k.ends_with("Texture")
                    && let Some(tex_obj) = v.as_object_mut()
                {
                    rebase_index(tex_obj, "index", tex_base);
                } else {
                    rebase_material_textures(v, tex_base);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                rebase_material_textures(item, tex_base);
            }
        }
        _ => {}
    }
}

fn terrain_layer_linear_color(preset: TerrainLayerPreset) -> [f32; 3] {
    match preset {
        TerrainLayerPreset::MossyGrass => [0.14, 0.26, 0.09],
        TerrainLayerPreset::SandyDirt => [0.36, 0.27, 0.17],
        TerrainLayerPreset::Cobblestone => [0.32, 0.30, 0.27],
        TerrainLayerPreset::StratifiedCliffRock => [0.22, 0.21, 0.19],
        TerrainLayerPreset::BeachSand => [0.58, 0.50, 0.35],
    }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn canon_f32(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}

// ---------------------------------------------------------------------------
// Analytic Unit Primitive Meshes (Spanning [-0.5, +0.5] Matching `rndr_motion`)
// ---------------------------------------------------------------------------

fn build_unit_box() -> RawMeshData {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
            ],
        ),
        (
            [1.0, 0.0, 0.0],
            [
                [0.5, -0.5, 0.5],
                [0.5, -0.5, -0.5],
                [0.5, 0.5, -0.5],
                [0.5, 0.5, 0.5],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-0.5, -0.5, -0.5],
                [-0.5, -0.5, 0.5],
                [-0.5, 0.5, 0.5],
                [-0.5, 0.5, -0.5],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-0.5, 0.5, 0.5],
                [0.5, 0.5, 0.5],
                [0.5, 0.5, -0.5],
                [-0.5, 0.5, -0.5],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-0.5, -0.5, -0.5],
                [0.5, -0.5, -0.5],
                [0.5, -0.5, 0.5],
                [-0.5, -0.5, 0.5],
            ],
        ),
    ];
    let face_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mut out = RawMeshData::default();
    for (n, corners) in faces {
        let base = out.positions.len() as u32;
        for (p, uv) in corners.into_iter().zip(face_uvs) {
            out.positions.push(p);
            out.normals.push(n);
            out.uvs.push(uv);
        }
        out.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    out
}

fn build_unit_plane() -> RawMeshData {
    RawMeshData {
        positions: vec![
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 0.0, -0.5],
            [-0.5, 0.0, -0.5],
        ],
        normals: vec![[0.0, 1.0, 0.0]; 4],
        uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        colors: None,
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

fn build_unit_sphere(slices: usize, stacks: usize) -> RawMeshData {
    let mut out = RawMeshData::default();
    let r = 0.5f32;
    for iy in 0..=stacks {
        let v = iy as f32 / stacks as f32;
        let phi = v * PI;
        let (sin_p, cos_p) = phi.sin_cos();
        for ix in 0..=slices {
            let u = ix as f32 / slices as f32;
            let theta = u * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let nx = sin_p * sin_t;
            let ny = cos_p;
            let nz = sin_p * cos_t;
            out.positions.push([nx * r, ny * r, nz * r]);
            out.normals.push([nx, ny, nz]);
            out.uvs.push([u, v]);
        }
    }
    let stride = slices + 1;
    for iy in 0..stacks {
        for ix in 0..slices {
            let a = (iy * stride + ix) as u32;
            let b = a + 1;
            let c = ((iy + 1) * stride + ix) as u32;
            let d = c + 1;
            out.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    out
}

fn build_unit_cylinder(segments: usize) -> RawMeshData {
    let mut out = RawMeshData::default();
    let r = 0.5f32;
    // Barrel
    for iy in 0..=1 {
        let y = if iy == 0 { -0.5 } else { 0.5 };
        let v = if iy == 0 { 1.0 } else { 0.0 };
        for ix in 0..=segments {
            let u = ix as f32 / segments as f32;
            let (s, c) = (u * TAU).sin_cos();
            out.positions.push([r * s, y, r * c]);
            out.normals.push([s, 0.0, c]);
            out.uvs.push([u, v]);
        }
    }
    let stride = segments + 1;
    for ix in 0..segments {
        let a = ix as u32;
        let b = a + 1;
        let c = (stride + ix) as u32;
        let d = c + 1;
        out.indices.extend_from_slice(&[a, b, d, a, d, c]);
    }
    // Top cap (+Y)
    let top_center = out.positions.len() as u32;
    out.positions.push([0.0, 0.5, 0.0]);
    out.normals.push([0.0, 1.0, 0.0]);
    out.uvs.push([0.5, 0.5]);
    let top_ring = out.positions.len() as u32;
    for ix in 0..segments {
        let (s, c) = (ix as f32 / segments as f32 * TAU).sin_cos();
        out.positions.push([r * s, 0.5, r * c]);
        out.normals.push([0.0, 1.0, 0.0]);
        out.uvs.push([0.5 + 0.5 * s, 0.5 - 0.5 * c]);
    }
    for ix in 0..segments {
        let next = (ix + 1) % segments;
        out.indices
            .extend_from_slice(&[top_center, top_ring + ix as u32, top_ring + next as u32]);
    }
    // Bottom cap (-Y)
    let bot_center = out.positions.len() as u32;
    out.positions.push([0.0, -0.5, 0.0]);
    out.normals.push([0.0, -1.0, 0.0]);
    out.uvs.push([0.5, 0.5]);
    let bot_ring = out.positions.len() as u32;
    for ix in 0..segments {
        let (s, c) = (ix as f32 / segments as f32 * TAU).sin_cos();
        out.positions.push([r * s, -0.5, r * c]);
        out.normals.push([0.0, -1.0, 0.0]);
        out.uvs.push([0.5 + 0.5 * s, 0.5 + 0.5 * c]);
    }
    for ix in 0..segments {
        let next = (ix + 1) % segments;
        out.indices
            .extend_from_slice(&[bot_center, bot_ring + next as u32, bot_ring + ix as u32]);
    }
    out
}

// ---------------------------------------------------------------------------
// Minimal Pure-Rust RGBA8 PNG Encoder (Stored DEFLATE, Zero Extra Crates)
// ---------------------------------------------------------------------------

fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    // Nearly every texture is opaque, and then three channels say it all.
    let opaque = rgba.as_chunks::<4>().0.iter().all(|texel| texel[3] == 255);
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = if opaque {
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?
    } else {
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?
    };
    if opaque {
        let texels = rgba.as_chunks::<4>().0;
        let rgb: Vec<u8> = texels.iter().flat_map(|t| [t[0], t[1], t[2]]).collect();
        writer.write_image_data(&rgb)?;
    } else {
        writer.write_image_data(rgba)?;
    }
    writer.finish()?;
    Ok(out)
}

fn _color_check(_: Color) {}
