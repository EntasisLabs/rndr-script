use rndr_animation::{AnimationPlugin, AnimationStage};
use rndr_canvas::SceneIndex;
use rndr_core::Sim;
use rndr_motion::glam::Vec3;
use rndr_pipeline::PipelineCache;
use rndr_space::{SpacePlugin, SpaceView};

const STUDIO: &str = include_str!("../examples/studio.gr");

#[test]
fn syntax_catalog_prechecks_with_zero_errors_and_zero_warnings() {
    let (catalog, warnings) = rndr_script::syntax_catalog().expect("syntax.gr must compile");
    assert!(
        warnings.is_empty(),
        "expected zero precheck warnings, got: {warnings:#?}"
    );
    for kw in [
        "screen",
        "chart",
        "graph",
        "space",
        "board",
        "doc",
        "scene3d",
        "canvas3d",
        "cutscene",
        "game",
        "character",
        "surface",
        "material",
        "asset",
        "controls",
        "hud",
        "world",
        "app",
    ] {
        assert!(
            catalog.syntax(kw).is_some(),
            "missing syntax declaration '{kw}'"
        );
    }
}

#[test]
fn studio_showcase_compiles_ext_ir_and_lowers_all_17_capabilities() {
    let ir = rndr_script::emit_ext_ir(STUDIO).expect("ext-ir emission must succeed");
    assert_eq!(ir["$ir"], "grapheme-ext/1");

    let bundle = rndr_script::compile_source(STUDIO).expect("studio.gr must compile and lower");
    assert_eq!(bundle.total_declarations(), 19);

    // 1. Screen -> mounts headlessly into rndr_core::App + UiPlugin + ViewBindings
    let screen = &bundle.screens["Studio"];
    assert_eq!(screen.window.title, "rndr Unified Studio");
    assert!(screen.glass);
    assert_eq!(screen.embeds.len(), 13);
    let (_app, _bindings) = screen
        .mount_headless()
        .expect("screen must mount headlessly");

    // 2. Chart -> validates and lays out into ChartScene with hit testing
    let chart = &bundle.charts["QuarterlyRevenue"];
    let scene = chart.scene();
    assert!(!scene.hits.is_empty());

    // 3. Graph -> runs headless ForceLayout
    let graph = &bundle.graphs["SystemMap"];
    assert_eq!(graph.graph.nodes.len(), 3);
    assert_eq!(graph.graph.edges.len(), 2);
    let layout = graph.run_layout();
    assert!(layout.position("core").is_some());

    // 4. Space -> spawns into Sim + SpacePlugin + SpaceView and supports choosing points
    let space = &bundle.spaces["Starfield"];
    let mut sim = Sim::new();
    sim.app.add_plugin(SpacePlugin);
    let sv = SpaceView::spawn(sim.world(), &space.title, space.scene.clone(), space.route);
    let view = sim.world().get_mut::<SpaceView>(sv.view).unwrap();
    view.choose("survey");
    assert_eq!(view.take_chosen(), ["survey"]);

    // 5. Board -> validated rndr_canvas Document with SceneIndex hit testing
    let board = &bundle.boards["Architecture"];
    assert_eq!(board.document.revision, 1);
    assert_eq!(board.document.scene.nodes.len(), 4);
    let index = SceneIndex::new(&board.document.scene.nodes);
    assert!(index.hit(rndr_canvas::Vec2::new(60.0, 80.0), 0.0).is_some());

    // 6. Doc -> parsed rndr_liquid LiquidDocument with typed blocks
    let doc = &bundle.docs["LaunchNotes"];
    assert!(doc.blocks().len() >= 2);

    // 7. Scene3d -> evaluates Scene3d across keyframed timeline + Wave 3 TAA, probes, volumetrics
    let s3d = &bundle.scenes3d["HeroStage"];
    let f0 = s3d.scene_at(0.0);
    let f60 = s3d.scene_at(60.0);
    assert_eq!(f0.cubes.len(), 2);
    assert_eq!(f60.cubes.len(), 2);
    assert!(
        (f60.cubes[1].position[1] - f0.cubes[1].position[1]).abs() > 0.5,
        "orb keyframe must animate Y position between frame 0 and frame 60"
    );
    assert!(f0.taa.is_some_and(|t| t.enabled));
    assert!(f0.volumetrics.is_some_and(|v| v.is_active()));
    assert_eq!(f0.probes.len(), 1);

    // 8. Cutscene -> spawns into Sim + AnimationPlugin + evaluates 3D CutsceneBridge3d performance
    let cs = &bundle.cutscenes["Intro"];
    let mut anim_sim = Sim::new();
    anim_sim.app.add_plugin(AnimationPlugin);
    let entity = AnimationStage::spawn(anim_sim.world(), cs.cutscene.clone());
    let painted = rndr_paint::frame(&mut anim_sim.app);
    assert!(!painted.draws.is_empty());
    assert!(anim_sim.world().get::<AnimationStage>(entity).is_some());

    let perf_samples = cs
        .bridge_3d
        .evaluate(&cs.cutscene, 24.0, Vec3::new(0.0, 1.5, 3.0), false);
    assert_eq!(perf_samples.len(), 1);
    assert_eq!(perf_samples[0].actor_name, "Nix");
    assert!(
        !perf_samples[0].morph_weights.is_empty(),
        "3D performance bridge must drive facial morphs from speak/express cues"
    );

    // 9. Game -> starts headless Play session with hero, hud, world, vehicles, ragdolls & rules
    let game = &bundle.games["CoinRush"];
    assert_eq!(game.hero_character.as_deref(), Some("Nix"));
    assert_eq!(game.controls.as_deref(), Some("ThirdPersonRig"));
    assert_eq!(game.hud.as_deref(), Some("ArcadeHud"));
    assert_eq!(game.world.as_deref(), Some("FrontierWorld"));
    assert_eq!(game.spawned_assets.len(), 1);
    assert_eq!(game.vehicles.len(), 1);
    assert_eq!(game.ragdolls.len(), 1);
    assert_eq!(game.pieces.len(), 4);
    assert_eq!(game.rules.len(), 2);
    assert!(game.start_play().is_some());

    // 10. Character -> generates a real binary .glb file
    let ch = &bundle.characters["Nix"];
    let glb = ch.to_glb().expect("character must export valid .glb");
    assert!(
        glb.starts_with(b"glTF"),
        "exported bytes must have glTF header"
    );
    assert!(glb.len() > 1024);

    // 11. Surfaces -> terminal, browser, media specs
    assert_eq!(bundle.surfaces.len(), 3);
    assert!(bundle.surfaces["Trailer"].surface_fit().is_some());

    // 12. Material -> Substance-style MaterialStack + PBR extension hints
    let mat = &bundle.materials["CobaltArmor"];
    assert!((mat.stack.patina_strength - 0.65).abs() < 1e-4);
    assert!(mat.stack.layers.len() >= 2);
    assert!((mat.pbr_hints.clearcoat_factor - 0.45).abs() < 1e-4);
    assert!((mat.pbr_hints.anisotropy_strength - 0.35).abs() < 1e-4);

    // 13. Asset -> 7-stage Merkle-hashed rndr_pipeline DAG + StreamingAssetBundle + cache hits
    let asset = &bundle.assets["AxleScout"];
    assert!(asset.streaming_bundle);
    let mut cache = PipelineCache::new();
    let sbundle = asset
        .compile_streaming_bundle(Some(&mat.stack), mat.pbr_hints, &mut cache)
        .expect("asset 7-stage streaming bundle must succeed");
    assert!(
        sbundle
            .glb_for_lod(0)
            .is_some_and(|b| b.starts_with(b"glTF")),
        "streaming bundle LOD 0 must contain valid glTF/GLB"
    );
    let cached = asset
        .compile(Some(&mat.stack), &mut cache)
        .expect("second compile should hit Merkle cache");
    assert!(
        cached.report.stages.iter().all(|s| s.cached),
        "identical recipe should hit cache on all 7 stages"
    );

    // 14. Controls -> PresentationCamera + bindings + HUD prompts
    let ctrl = &bundle.controls["ThirdPersonRig"];
    assert_eq!(ctrl.bindings.len(), 4);
    assert_eq!(ctrl.prompts.len(), 1);
    let _cam = ctrl.camera();

    // 15. HUD -> declarative .hud.json format
    let hud = &bundle.huds["ArcadeHud"];
    let hud_json = hud.to_hud_json();
    assert_eq!(hud_json["look"], "arcade");
    assert_eq!(hud_json["parts"].as_array().unwrap().len(), 6);
    assert_eq!(hud_json["try"]["coins"], 12);

    // 16. World -> headless WorldStreamer + deterministic procedural terrain cells
    let world = &bundle.worlds["FrontierWorld"];
    let mut streamer = world.into_streamer().expect("world streamer must validate");
    let diff = streamer.update(Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), &world.generator);
    assert!(
        !diff.loaded_cells.is_empty(),
        "world streamer must activate cells around origin"
    );

    // 17. App -> E2E manifest tying everything together
    let app = &bundle.apps["RndrStudioApp"];
    assert_eq!(app.entry_screen.as_deref(), Some("Studio"));
    assert_eq!(app.controls.as_deref(), Some("ThirdPersonRig"));
    assert_eq!(app.game.as_deref(), Some("CoinRush"));
    assert_eq!(app.cutscene.as_deref(), Some("Intro"));
    assert_eq!(app.hud.as_deref(), Some("ArcadeHud"));
    assert_eq!(app.world.as_deref(), Some("FrontierWorld"));
    assert_eq!(app.includes.len(), 3);
}

#[test]
fn rejects_unknown_embed_target() {
    let bad = r#"
        screen Broken {
            embed chart "DoesNotExist"
        }
    "#;
    let err = rndr_script::compile_source(bad).unwrap_err();
    assert!(
        err.to_string()
            .contains("embeds unknown chart 'DoesNotExist'"),
        "unexpected error: {err}"
    );
}

#[test]
fn rejects_unknown_asset_material_reference() {
    let bad = r#"
        asset Broken {
            material: "MissingMat"
            sdf union sphere { radius: 0.5 }
        }
    "#;
    let err = rndr_script::compile_source(bad).unwrap_err();
    assert!(
        err.to_string()
            .contains("references unknown material 'MissingMat'"),
        "unexpected error: {err}"
    );
}

#[test]
fn rejects_unknown_game_hero_character() {
    let bad = r#"
        game Broken {
            hero "Ghost"
            place goal at 0 0 10
        }
    "#;
    let err = rndr_script::compile_source(bad).unwrap_err();
    assert!(
        err.to_string().contains("unknown character 'Ghost'"),
        "unexpected error: {err}"
    );
}

#[test]
fn rejects_unknown_app_entry_screen() {
    let bad = r#"
        app Broken {
            entry_screen: "NoSuchScreen"
        }
    "#;
    let err = rndr_script::compile_source(bad).unwrap_err();
    assert!(
        err.to_string()
            .contains("unknown entry_screen 'NoSuchScreen'"),
        "unexpected error: {err}"
    );
}

#[test]
fn rejects_invalid_enum_via_grapheme_syntax_precheck() {
    let bad = r#"
        chart Bad as hologram {
            categories values("A", "B")
            series "s" "S" values(1, 2)
        }
    "#;
    assert!(rndr_script::compile_source(bad).is_err());
}

#[test]
fn rejects_duplicate_vertex_ids_via_unique_constraint() {
    let bad = r#"
        graph Dup {
            vertex "a" "First"
            vertex "a" "Second"
        }
    "#;
    assert!(rndr_script::compile_source(bad).is_err());
}

#[test]
fn compiles_isle_of_embers_six_scene_demo() {
    let src = include_str!("../examples/isle_of_embers.gr");
    let bundle = rndr_script::compile_source(src).expect("isle_of_embers.gr should compile");

    assert_eq!(bundle.scenes3d.len(), 6);
    assert_eq!(bundle.characters.len(), 5);
    assert_eq!(bundle.materials.len(), 3);
    assert_eq!(bundle.huds.len(), 1);
    assert_eq!(bundle.worlds.len(), 1);
    assert_eq!(bundle.apps.len(), 1);

    let stairs = &bundle.scenes3d["S01_StairwayApproach"];
    assert!(stairs.fog.is_some());
    assert!(!stairs.spline_stairs.is_empty());
    assert!(!stairs.rock_formations.is_empty());
    assert!(stairs.vegetation.is_some());
    assert!(stairs.lightmap.is_some());

    let courtyard = &bundle.scenes3d["S02_SanctuaryCourtyard"];
    assert!(courtyard.terrain.is_some());
    assert!(courtyard.terrain.as_ref().is_some_and(|t| {
        t.materials.as_ref().is_some_and(|m| {
            m.tile_resolution == 512 && m.parallax_scale > 0.01 && m.anti_tiling > 0.5
        })
    }));
    assert!(courtyard.contact_shadow_strength.unwrap_or(0.0) > 0.5);
    assert_eq!(courtyard.shadow_map_resolution, Some(2048));
    assert_eq!(courtyard.tonemap, Some(rndr_motion::TonemapMode::AgxFilmic));
    assert!(courtyard.lights.len() >= 3);
    assert!(courtyard.emitters.len() >= 2);
    assert_eq!(courtyard.placed_heroes.len(), 4);
    assert!(!courtyard.clutter_specs.is_empty());
    assert!(!courtyard.spline_fences.is_empty());
    assert!(!courtyard.stone_ruins.is_empty());

    let overlook = &bundle.scenes3d["S03_CliffsideOverlook"];
    assert!(
        overlook
            .post_fx
            .is_some_and(|p| p.dof_aperture.unwrap_or(0.0) > 0.1)
    );

    let village = &bundle.scenes3d["S04_ThatchVillage"];
    assert!(village.thatch_cottages.len() >= 3);
    assert!(village.timber_structures.len() >= 2);

    let outpost = &bundle.scenes3d["S05_CoastalOutpost"];
    assert!(outpost.camera.ortho_height.is_some());
    assert!(outpost.water.is_some());

    let docks = &bundle.scenes3d["S06_HarborDocks"];
    assert!(docks.water.is_some());
    assert!(docks.spline_docks.len() >= 3);

    let scene = courtyard
        .build_render_scene(0.0, &bundle.materials, &bundle.characters, &bundle.assets)
        .expect("render scene should build");
    assert!(!scene.cubes.is_empty());
    assert!(scene.contact_shadow_strength > 0.5);
    assert_eq!(scene.shadow_map_resolution, 2048);
    assert_eq!(scene.tonemap, rndr_motion::TonemapMode::AgxFilmic);
    assert!(
        scene
            .terrain
            .as_ref()
            .is_some_and(|t| t.materials.is_some())
    );
    assert!(scene.vegetation.is_some());
    assert!(scene.lightmap.is_some());
    assert!(!scene.probes.is_empty());
    assert!(!scene.decals.is_empty());
    assert!(scene.lights.len() >= 3);
}

#[test]
fn interactive_play_controller_drives_party_camera_and_zones() {
    use rndr_core::{Input, KeyCode, KeyEvent, LogicalKey, Modifiers, NamedKey, PointerButton};
    use rndr_script::play::{FormationKind, PlayController};

    let src = include_str!("../examples/isle_of_embers.gr");
    let bundle = rndr_script::compile_source(src).expect("isle_of_embers.gr should compile");
    let mut ctrl = PlayController::new(bundle, Some("S02_SanctuaryCourtyard"))
        .expect("PlayController should initialize on S02");

    assert_eq!(ctrl.scene_names().len(), 6);
    assert_eq!(ctrl.active_name(), "S02_SanctuaryCourtyard");
    assert_eq!(ctrl.formation(), FormationKind::Diamond);
    assert!(ctrl.show_hud());

    let allies_before: Vec<_> = ctrl
        .active_scene()
        .actors
        .iter()
        .filter(|a| a.is_ally)
        .map(|a| a.position)
        .collect();
    assert!(
        allies_before.len() >= 3,
        "expected 3+ allied heroes in courtyard"
    );

    // 1. Left-click near center of viewport to command party formation to move.
    let mut click_input = Input::default();
    click_input.pointer.position = [460.0, 460.0];
    click_input.pointer.pressed = true;
    click_input.pointer.down = true;
    click_input.pointer.button = PointerButton::Left;
    ctrl.step(&click_input, [1280.0, 720.0], 1.0 / 60.0)
        .expect("click step should succeed");
    assert!(
        ctrl.move_goal().is_some(),
        "left-click on terrain should set a tactical move goal"
    );

    // Advance 20 simulation frames so party marches visibly toward the clicked point.
    let idle = Input::default();
    for _ in 0..20 {
        ctrl.step(&idle, [1280.0, 720.0], 1.0 / 60.0).unwrap();
    }
    let moved_dist: f32 = ctrl
        .active_scene()
        .actors
        .iter()
        .filter(|a| a.is_ally)
        .zip(allies_before.iter())
        .map(|(a, prev)| (a.position - *prev).length())
        .sum();
    assert!(
        moved_dist > 0.5,
        "allied party should march toward clicked terrain goal (total dist={moved_dist})"
    );

    // 2. Cycle formation (F), toggle Ortho lens (O), toggle HUD (H), and pan camera (W).
    let mut key_input = Input::default();
    key_input
        .keys
        .push(KeyEvent::character('f', Modifiers::new()));
    key_input
        .keys
        .push(KeyEvent::character('o', Modifiers::new()));
    key_input
        .keys
        .push(KeyEvent::character('h', Modifiers::new()));
    key_input
        .keys
        .push(KeyEvent::character('w', Modifiers::new()));
    let cam_before = ctrl.camera();
    ctrl.step(&key_input, [1280.0, 720.0], 0.05).unwrap();
    assert_eq!(ctrl.formation(), FormationKind::Line);
    assert!(ctrl.camera().ortho_height.is_some());
    assert!(!ctrl.show_hud());
    assert!((ctrl.camera().target - cam_before.target).length() > 0.05);

    // 3. Switch zones via Digit(6) -> S06_HarborDocks and Tab -> wraps to S01_StairwayApproach.
    let mut jump = Input::default();
    jump.keys.push(KeyEvent {
        logical: LogicalKey::Character('6'),
        text: Some("6".into()),
        code: Some(KeyCode::Digit(6)),
        modifiers: Modifiers::new(),
        repeat: false,
        released: false,
        synthetic: false,
        order: KeyEvent::UNORDERED,
    });
    ctrl.step(&jump, [1280.0, 720.0], 1.0 / 60.0).unwrap();
    assert_eq!(ctrl.active_name(), "S06_HarborDocks");

    let mut tab = Input::default();
    tab.keys
        .push(KeyEvent::named(NamedKey::Tab, Modifiers::new()));
    ctrl.step(&tab, [1280.0, 720.0], 1.0 / 60.0).unwrap();
    assert_eq!(ctrl.active_name(), "S01_StairwayApproach");
}

#[test]
fn compiles_starter_template_and_builds_playable_scene() {
    let src = include_str!("../capabilities/rndr/templates/starter/main.gr");
    let bundle = rndr_script::compile_source(src).expect("starter main.gr should compile");
    assert_eq!(bundle.scenes3d.len(), 1);
    assert_eq!(bundle.characters.len(), 2);

    let sc = &bundle.scenes3d["CoastalShrine"];
    let playable = sc
        .build_playable_scene(0.0, &bundle.materials, &bundle.characters, &bundle.assets)
        .expect("starter playable scene should build");
    assert_eq!(playable.actors.len(), 2);
    assert!(playable.actors.iter().all(|a| a.is_ally));
}

#[test]
fn capability_manifest_conforms_to_native_grapheme_v1_spec() {
    let raw = include_str!("../capabilities/rndr/capability.json");
    let manifest: serde_json::Value =
        serde_json::from_str(raw).expect("capability.json must be valid JSON");

    assert_eq!(manifest["$schema"], "grapheme.capability/v1");
    assert_eq!(manifest["id"], "rndr-script");
    assert_eq!(manifest["runtime"]["kind"], "native");
    assert_eq!(manifest["runtime"]["native_bin"], "bin/rndr-script");
    assert_eq!(manifest["cli"]["command"], "rndr-script");
    assert_eq!(manifest["cli"]["interactive"], true);
    assert_eq!(manifest["compiler"]["syntax_source"], "syntax.gr");
    assert_eq!(
        manifest["compiler"]["syntax_catalog"],
        "syntax.catalog.json"
    );
    let grants = manifest["grants"]["requires"]
        .as_array()
        .expect("grants.requires must be an array");
    assert!(
        grants.iter().any(|g| g == "exec.native"),
        "native capability must declare exec.native grant"
    );
    let templates = manifest["templates"]
        .as_array()
        .expect("templates must be an array");
    assert!(
        templates.iter().any(|t| t["id"] == "starter"),
        "capability should ship the 'starter' template"
    );
}

#[test]
fn exports_env_kit_glbs_readable_by_rndr_model() {
    let src = include_str!("../examples/isle_of_embers.gr");
    let bundle = rndr_script::compile_source(src).expect("isle_of_embers.gr should compile");

    let village = &bundle.scenes3d["S04_ThatchVillage"];
    assert!(village.has_env_kit_assets());
    let cooked = village.cook_env_kit();
    assert!(
        cooked
            .assets
            .iter()
            .any(|a| a.kind == "thatch_cottage_body"),
        "expected thatched cottage body GLB"
    );
    assert!(
        cooked
            .assets
            .iter()
            .any(|a| a.kind == "thatch_cottage_roof"),
        "expected thatched cottage roof GLB"
    );
    assert!(
        cooked.assets.iter().any(|a| a.kind == "timber_structure"),
        "expected timber structure GLB"
    );

    let docks = &bundle.scenes3d["S06_HarborDocks"];
    let dock_kit = docks.cook_env_kit();
    assert!(
        dock_kit.assets.iter().any(|a| a.kind == "spline_dock"),
        "expected spline dock GLB"
    );

    // Every exported env_kit GLB must be a valid glTF 2.0 binary loadable by rndr_motion::Model::read.
    for item in cooked.assets.iter().chain(dock_kit.assets.iter()) {
        assert!(
            item.asset.glb_bytes.starts_with(b"glTF"),
            "asset '{}' missing glTF binary header",
            item.asset.name
        );
        assert!(item.asset.vertex_count > 0);
        assert!(item.asset.triangle_count > 0);
        let _decoded = rndr_motion::Model::read(item.asset.glb_bytes.clone()).unwrap_or_else(|e| {
            panic!(
                "rndr_motion::Model::read failed for env_kit asset '{}': {e}",
                item.asset.name
            )
        });
    }
}

#[test]
fn agent_skill_manifest_and_cheatsheet_examples_are_valid() {
    let skill_md = include_str!("../.agents/skills/rndr-script/SKILL.md");
    let cheatsheet_md = include_str!("../.agents/skills/rndr-script/references/dsl-cheatsheet.md");
    let agents_md = include_str!("../AGENTS.md");

    // 1. Validate Agent Skill YAML frontmatter and progressive-disclosure link.
    assert!(
        skill_md.starts_with("---\n"),
        "SKILL.md must begin with YAML frontmatter"
    );
    let frontmatter_end = skill_md[4..]
        .find("\n---\n")
        .expect("SKILL.md must close YAML frontmatter with '---'");
    let frontmatter = &skill_md[4..4 + frontmatter_end];
    assert!(
        frontmatter.contains("name: rndr-script"),
        "SKILL.md frontmatter must declare `name: rndr-script`"
    );
    assert!(
        frontmatter.contains("description:"),
        "SKILL.md frontmatter must declare `description:`"
    );
    assert!(
        skill_md.contains("./references/dsl-cheatsheet.md"),
        "SKILL.md should link to ./references/dsl-cheatsheet.md"
    );
    assert!(
        agents_md.contains(".agents/skills/rndr-script/SKILL.md"),
        "AGENTS.md must point agents to .agents/skills/rndr-script/SKILL.md"
    );

    // 2. Compile every ```grapheme snippet in the DSL cheatsheet so agents never copy stale syntax.
    let mut snippets = Vec::new();
    let mut rest = cheatsheet_md;
    while let Some(start) = rest.find("```grapheme\n") {
        let after_fence = &rest[start + "```grapheme\n".len()..];
        let end = after_fence
            .find("\n```")
            .expect("unclosed ```grapheme fence in dsl-cheatsheet.md");
        snippets.push(&after_fence[..end]);
        rest = &after_fence[end + "\n```".len()..];
    }
    assert!(
        snippets.len() >= 2,
        "expected at least 2 ```grapheme examples in dsl-cheatsheet.md, found {}",
        snippets.len()
    );
    for (idx, snippet) in snippets.iter().enumerate() {
        rndr_script::compile_source(snippet).unwrap_or_else(|e| {
            panic!("dsl-cheatsheet.md ```grapheme snippet #{idx} failed to compile:\n{e}");
        });
    }
}

#[test]
fn scene3d_exports_complete_glb_readable_by_rndr_model() {
    let src = include_str!("../examples/isle_of_embers.gr");
    let bundle = rndr_script::compile_source(src).expect("isle_of_embers.gr should compile");

    for scene_name in ["S02_SanctuaryCourtyard", "S06_HarborDocks"] {
        let sc = &bundle.scenes3d[scene_name];
        let glb = sc
            .to_glb(0.0, &bundle.materials, &bundle.characters, &bundle.assets)
            .unwrap_or_else(|e| panic!("scene '{scene_name}' to_glb failed: {e}"));

        assert!(
            glb.starts_with(b"glTF"),
            "scene '{scene_name}' export must start with glTF binary header"
        );
        assert!(
            glb.len() > 32_768,
            "scene '{scene_name}' GLB should contain full terrain, props, clutter, and heroes ({} bytes)",
            glb.len()
        );

        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let root: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len])
            .expect("scene GLB JSON chunk must be valid JSON");
        assert!(
            root["meshes"].as_array().is_some_and(|m| m.len() >= 10),
            "scene '{scene_name}' GLB should export multiple meshes (terrain, heroes, clutter, env_kit)"
        );
        assert!(
            root["materials"].as_array().is_some_and(|m| m.len() >= 5),
            "scene '{scene_name}' GLB should export multiple PBR materials"
        );

        // Must decode cleanly back into `rndr_motion::Model::read`.
        let _model = rndr_motion::Model::read(glb).unwrap_or_else(|e| {
            panic!("rndr_motion::Model::read failed on exported scene '{scene_name}.glb': {e}")
        });
    }
}

#[test]
fn hyper_realistic_character_exposes_skin_hair_eyes_heritage_and_tailoring() {
    let src = include_str!("../examples/photoreal_assets.gr");
    let bundle = rndr_script::compile_source(src).expect("photoreal_assets.gr should compile");

    let elena = &bundle.characters["ElenaVance"];
    assert_eq!(elena.person.style, rndr_character::Style::Real);
    assert!((elena.person.build.ideal - 0.72).abs() < 1e-4);
    assert!((elena.person.build.looks[0] - 0.15).abs() < 1e-4);
    assert!((elena.person.build.looks[1] - 0.20).abs() < 1e-4);
    assert!((elena.person.build.looks[2] - 0.65).abs() < 1e-4);
    assert!((elena.person.complexion.blush - 0.34).abs() < 1e-4);
    assert!((elena.person.complexion.lipstick - 0.22).abs() < 1e-4);
    assert!((elena.person.build.detail("Cheekbones") - 0.35).abs() < 1e-4);
    assert!(elena.person.clothes.len() >= 5);
    assert!((elena.person.clothes[1].loose - 0.32).abs() < 1e-4);

    let glb = elena
        .to_glb()
        .expect("hyper-realistic character must export .glb");
    assert!(glb.starts_with(b"glTF"));
    let roundtrip =
        rndr_character::Person::from_glb(&glb).expect("Person::from_glb must round-trip");
    assert_eq!(roundtrip.style, rndr_character::Style::Real);
    let _model =
        rndr_motion::Model::read(glb).expect("rndr_motion::Model::read must load character GLB");

    // Misspelled slider names must fail fast with a helpful suggestion.
    let bad = r#"
        character BadSlider {
            slider "jaw_widdth" 0.3
        }
    "#;
    let err = rndr_script::compile_source(bad).unwrap_err();
    assert!(
        err.to_string().contains("rndr-script sliders"),
        "expected slider discovery hint, got: {err}"
    );
}

#[test]
fn asset_supports_all_four_modeling_lanes_quality_presets_and_pbr_extensions() {
    let src = include_str!("../examples/photoreal_assets.gr");
    let bundle = rndr_script::compile_source(src).expect("photoreal_assets.gr should compile");

    let mut cache = PipelineCache::new();
    for (asset_name, expected_ext) in [
        ("RoyalAmphora", Some("KHR_materials_clearcoat")),
        ("TemplarSword", Some("KHR_materials_anisotropy")),
        ("DragonBuckler", Some("KHR_materials_anisotropy")),
    ] {
        let asset = &bundle.assets[asset_name];
        let mat = asset
            .material_ref
            .as_deref()
            .and_then(|m| bundle.materials.get(m));
        let compiled = asset
            .compile_with_pbr(
                mat.map(|m| &m.stack),
                mat.map(|m| m.pbr_hints).unwrap_or_default(),
                &mut cache,
            )
            .unwrap_or_else(|e| panic!("asset '{asset_name}' failed to compile: {e}"));
        let glb = compiled
            .glb_bytes
            .as_ref()
            .expect("asset must emit GLB bytes");
        assert!(glb.starts_with(b"glTF"));

        if let Some(ext_name) = expected_ext {
            let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json_str = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
            assert!(
                json_str.contains(ext_name),
                "expected '{asset_name}.glb' to carry PBR extension '{ext_name}'"
            );
        }

        let _model = rndr_motion::Model::read(glb.clone()).unwrap_or_else(|e| {
            panic!("rndr_motion::Model::read failed on '{asset_name}.glb': {e}")
        });
    }

    // Verify SDF lane with `rig: biped` and `intersect` op compiles and exports a valid rigged GLB.
    let biped_src = r##"
        material SkinMat {
            preset: human_skin
            primary_color: "#c89476"
        }
        asset BipedSculpt {
            quality: draft
            material: "SkinMat"
            rig: biped
            sdf union rounded_box { x: 0.0 y: 1.15 z: 0.0 sx: 0.20 sy: 0.28 sz: 0.14 rounding: 0.06 }
            sdf smooth_union sphere { x: 0.0 y: 1.62 z: 0.0 radius: 0.14 blend: 0.05 }
            sdf smooth_union capsule { x: 0.11 y: 0.90 z: 0.0 ex: 0.11 ey: 0.08 ez: 0.0 thickness: 0.08 blend: 0.04 }
            sdf smooth_union capsule { x: -0.11 y: 0.90 z: 0.0 ex: -0.11 ey: 0.08 ez: 0.0 thickness: 0.08 blend: 0.04 }
        }
    "##;
    let biped_bundle = rndr_script::compile_source(biped_src).expect("biped asset must compile");
    let mat = &biped_bundle.materials["SkinMat"];
    let compiled = biped_bundle.assets["BipedSculpt"]
        .compile_with_pbr(Some(&mat.stack), mat.pbr_hints, &mut cache)
        .expect("biped SDF asset pipeline must succeed");
    let glb = compiled
        .glb_bytes
        .expect("biped asset must emit rigged GLB");
    assert!(glb.starts_with(b"glTF"));
    let _model =
        rndr_motion::Model::read(glb).expect("rndr_motion::Model::read must load biped GLB");
}

#[test]
fn creature_geometry_masks_combine_cavity_height_and_streaks() {
    let src = r##"
material BruteFlesh {
    preset: creature_flesh
    primary_color: "#8a8478"
    secondary_color: "#cfc6b4"
    accent_color: "#3a1210"
    layer "DriedBlood" {
        finish: dried_blood
        mask: cavity
        with: height
        also: noise
        combine: multiply
        contrast: 1.5
        from_y: 1.2
        to_y: 0.1
        scale: 9.0
        breakup: 0.42
    }
    layer "EdgeWornBone" {
        finish: bone
        mask: convex
        threshold: 0.58
        breakup: 0.30
    }
}
material RustyChain {
    preset: rusty_chain_metal
    primary_color: "#2c2d30"
    secondary_color: "#8b8e93"
    accent_color: "#6b3819"
    layer "DripRust" {
        finish: rust
        mask: cavity
        with: streaks
        combine: add
        stretch: 6.5
    }
}
asset BruteBust {
    quality: draft
    material: "BruteFlesh"
    sdf union sphere { x: 0.0 y: 0.55 z: 0.0 radius: 0.42 }
    sdf smooth_union sphere { x: 0.0 y: 1.05 z: 0.0 radius: 0.28 blend: 0.10 }
    sdf subtract sphere { x: 0.10 y: 1.10 z: 0.20 radius: 0.07 }
    sdf subtract sphere { x: -0.10 y: 1.10 z: 0.20 radius: 0.07 }
}
"##;
    let bundle = rndr_script::compile_source(src).expect("creature mask source must compile");
    let flesh = &bundle.materials["BruteFlesh"];
    assert!(flesh.stack.layers.len() >= 6);
    assert!(
        flesh
            .stack
            .layers
            .iter()
            .any(|layer| layer.name == "DriedBlood")
    );
    assert!(
        flesh
            .stack
            .layers
            .iter()
            .any(|layer| layer.mask.needs_geometry())
    );

    let chain = &bundle.materials["RustyChain"];
    assert!(
        chain
            .stack
            .layers
            .iter()
            .any(|layer| layer.name == "DripRust")
    );

    let mut cache = PipelineCache::new();
    let compiled = bundle.assets["BruteBust"]
        .compile_with_pbr(Some(&flesh.stack), flesh.pbr_hints, &mut cache)
        .expect("creature flesh asset must bake");
    let glb = compiled
        .glb_bytes
        .expect("creature flesh asset must emit GLB");
    assert!(glb.starts_with(b"glTF"));
}

#[test]
fn creature_curve_strokes_compile_and_legacy_stamps_still_work() {
    let src = r##"
        material BruteHide {
            preset: ossified_brute_flesh
            primary_color: "#8a7a68"
        }
        asset BruteTorsoArm {
            quality: standard
            material: "BruteHide"
            subdivision_levels: 2
            poly cylinder { radius: 0.28 height: 0.92 segments: 20 rings: 4 }
            stroke clay {
                radius: 0.11 strength: 0.18 spacing: 0.28 level: 2 mirror: x curve: spline
                pt 0.10 0.22 0.24 { radius: 0.12 pressure: 1.0 }
                pt 0.12 0.08 0.26 { radius: 0.11 pressure: 0.9 }
                pt 0.09 -0.06 0.25 { radius: 0.09 pressure: 0.75 }
            }
            stroke inflate {
                radius: 0.09 strength: 0.16 spacing: 0.30 level: 2 mirror: none
                pt 0.26 0.28 0.04
                pt 0.34 0.10 0.02
                pt 0.36 -0.10 0.00
            }
            stroke crease {
                radius: 0.035 strength: 0.14 spacing: 0.22 level: 2 mirror: x
                pt 0.04 0.30 0.27
                pt 0.03 0.05 0.28
                pt 0.02 -0.22 0.26
            }
            stroke pinch {
                radius: 0.024 strength: 0.40 spacing: 0.16 level: 2 mirror: none
                pt 0.00 0.20 0.28
                pt 0.00 -0.16 0.27
            }
            stroke flatten {
                radius: 0.08 strength: 0.55 spacing: 0.32 level: 2 mirror: x
                pt -0.08 -0.18 0.26
                pt 0.00 -0.20 0.27
                pt 0.08 -0.18 0.26
            }
            stroke crease {
                radius: 0.028 strength: 0.12 spacing: 0.24 level: 2 mirror: none alpha: scar
                pt 0.33 0.16 0.08
                pt 0.35 0.02 0.07
                pt 0.34 -0.12 0.05
            }
            stamp soft_dome at 0.0 0.46 0.0 { extent: 0.16 strength: 0.02 level: 1 }
        }
    "##;
    let bundle = rndr_script::compile_source(src).expect("curve stroke asset should compile");
    let asset = &bundle.assets["BruteTorsoArm"];
    match &asset.recipe.source {
        rndr_pipeline::GeometrySource::Multires {
            stamps, strokes, ..
        } => {
            assert_eq!(stamps.len(), 1, "legacy soft_dome stamp must still lower");
            assert!(
                strokes.len() >= 6,
                "expected curve strokes on the creature torso/arm, got {}",
                strokes.len()
            );
            assert!(strokes.iter().any(|s| s.mirror.is_some()));
            assert!(strokes.iter().any(|s| s.mirror.is_none()));
        }
        other => panic!("expected Multires source, got {other:?}"),
    }

    let mut cache = PipelineCache::new();
    let compiled = asset
        .compile(None, &mut cache)
        .expect("creature stroke asset must compile through the pipeline");
    assert!(compiled.high_poly.triangle_count() > 0);

    let buckler_src = include_str!("../examples/photoreal_assets.gr");
    let buckler_bundle =
        rndr_script::compile_source(buckler_src).expect("photoreal_assets.gr should compile");
    match &buckler_bundle.assets["DragonBuckler"].recipe.source {
        rndr_pipeline::GeometrySource::Multires {
            stamps, strokes, ..
        } => {
            assert_eq!(stamps.len(), 3);
            assert!(strokes.is_empty());
        }
        other => panic!("DragonBuckler should stay a stamp-only Multires asset, got {other:?}"),
    }
}

#[test]
fn stroke_image_alpha_requires_path_and_legacy_unknown_stamp_still_fails() {
    let missing_path = r#"
        asset BadStroke {
            poly cylinder { radius: 0.2 height: 0.4 }
            stroke clay {
                alpha: image
                pt 0.0 0.0 0.2
            }
        }
    "#;
    let err = rndr_script::compile_source(missing_path).unwrap_err();
    assert!(
        err.to_string().contains("alpha_path"),
        "expected alpha_path error, got: {err}"
    );

    let bad_stamp = r#"
        asset BadStamp {
            poly cylinder { radius: 0.2 height: 0.4 }
            stamp wrinkle at 0.0 0.0 0.2 { extent: 0.1 strength: 0.02 }
        }
    "#;
    assert!(rndr_script::compile_source(bad_stamp).is_err());
}

#[test]
fn horned_brute_anatomy_sdf_compiles_and_exports_rigged_glb() {
    let src = r##"
        material BruteHide {
            preset: organic_creature_hide
            primary_color: "#8d847a"
            secondary_color: "#d2c8ba"
        }
        asset HornedBrute {
            quality: draft
            material: "BruteHide"
            rig: biped
            retopo_triangles: 0
            sdf union ellipsoid { x: 0.0 y: 0.94 z: 0.0 sx: 0.22 sy: 0.14 sz: 0.16 }
            sdf smooth_union ellipsoid { x: 0.03 y: 1.40 z: 0.02 sx: 0.34 sy: 0.20 sz: 0.17 blend: 0.10 }
            sdf smooth_union skull { x: 0.0 y: 1.74 z: 0.05 sx: 0.16 sy: 0.17 sz: 0.16 blend: 0.05 }
            sdf smooth_union spiral_horn { x: 0.12 y: 1.84 z: 0.02 ex: 0.32 ey: 2.16 ez: -0.16 thickness: 0.070 tip_thickness: 0.016 radius: 0.055 turns: 1.45 blend: 0.04 }
            sdf smooth_union spiral_horn { x: -0.12 y: 1.84 z: 0.02 ex: -0.26 ey: 2.08 ez: -0.20 thickness: 0.064 tip_thickness: 0.016 radius: 0.048 turns: 1.20 blend: 0.04 }
            sdf smooth_union rib { x: -0.06 y: 1.40 z: 0.15 radius: 0.19 thickness: 0.032 arc: 155 ry: 202 ax: 0.05 ay: 0.06 az: 1.0 blend: 0.028 }
            sdf smooth_union muscle { x: 0.30 y: 1.46 z: 0.02 ex: 0.50 ey: 1.22 ez: 0.04 thickness: 0.095 tip_thickness: 0.078 belly: 0.155 blend: 0.06 }
            sdf smooth_union muscle { x: 0.50 y: 1.22 z: 0.04 ex: 0.68 ey: 1.02 ez: 0.08 thickness: 0.088 tip_thickness: 0.070 belly: 0.135 blend: 0.05 }
            sdf smooth_union long_bone { x: -0.28 y: 1.46 z: 0.00 ex: -0.48 ey: 1.22 ez: 0.02 thickness: 0.058 radius: 0.082 blend: 0.035 }
            sdf smooth_union long_bone { x: -0.48 y: 1.22 z: 0.04 ex: -0.66 ey: 1.02 ez: 0.06 thickness: 0.040 radius: 0.058 blend: 0.028 }
            sdf smooth_union muscle { x: 0.15 y: 0.92 z: 0.00 ex: 0.14 ey: 0.50 ez: 0.03 thickness: 0.130 tip_thickness: 0.100 belly: 0.195 blend: 0.06 }
            sdf smooth_union muscle { x: -0.15 y: 0.92 z: 0.00 ex: -0.14 ey: 0.50 ez: 0.03 thickness: 0.130 tip_thickness: 0.100 belly: 0.195 blend: 0.06 }
            sdf smooth_union muscle { x: 0.14 y: 0.50 z: 0.03 ex: 0.13 ey: 0.12 ez: 0.04 thickness: 0.108 tip_thickness: 0.082 belly: 0.140 blend: 0.045 }
            sdf smooth_union muscle { x: -0.14 y: 0.50 z: 0.03 ex: -0.13 ey: 0.12 ez: 0.04 thickness: 0.108 tip_thickness: 0.082 belly: 0.140 blend: 0.045 }
            sdf smooth_union rounded_box { x: 0.13 y: 0.06 z: 0.11 sx: 0.10 sy: 0.05 sz: 0.16 rounding: 0.024 blend: 0.03 }
            sdf smooth_union rounded_box { x: -0.13 y: 0.06 z: 0.11 sx: 0.10 sy: 0.05 sz: 0.16 rounding: 0.024 blend: 0.03 }
            displace fbm { amplitude: 0.007 frequency: 5.5 octaves: 3 seed: 11 x: 0.20 y: 1.42 z: 0.08 radius: 0.36 falloff: 0.12 }
        }
    "##;
    let bundle = rndr_script::compile_source(src).expect("horned brute anatomy must compile");
    let asset = &bundle.assets["HornedBrute"];
    assert_eq!(asset.rig_kind, "biped");
    assert!(
        asset.recipe.retopo.enabled,
        "retopo_triangles 0 must still unwrap UVs"
    );
    assert_eq!(asset.recipe.retopo.target_triangles, 0);
    match &asset.recipe.source {
        rndr_pipeline::GeometrySource::Sdf { field, .. } => {
            assert!(
                field.nodes.len() >= 16,
                "brute blockout should contain anatomical sdf nodes"
            );
            assert!(
                field.nodes.iter().any(|node| matches!(
                    node.primitive,
                    rndr_pipeline::SdfPrimitive::Skull { .. }
                )),
                "brute needs a skull form"
            );
            assert!(
                field.nodes.iter().any(|node| matches!(
                    node.primitive,
                    rndr_pipeline::SdfPrimitive::LongBone { .. }
                )),
                "brute needs a skeletal arm of long bones"
            );
            assert!(
                field.nodes.iter().any(|node| matches!(
                    node.primitive,
                    rndr_pipeline::SdfPrimitive::Muscle { .. }
                )),
                "brute needs muscle bellies"
            );
            assert!(
                field
                    .nodes
                    .iter()
                    .any(|node| matches!(node.primitive, rndr_pipeline::SdfPrimitive::Rib { .. })),
                "brute needs rib arcs"
            );
            assert!(
                field.nodes.iter().any(|node| matches!(
                    node.primitive,
                    rndr_pipeline::SdfPrimitive::SpiralHorn { .. }
                )),
                "brute needs spiral horns"
            );
            assert!(
                !field.displacements.is_empty(),
                "brute should carry sdf displacement"
            );
            assert!(
                field
                    .nodes
                    .iter()
                    .all(|node| node.mirror == rndr_pipeline::SdfMirror::None),
                "asymmetry is the default; this brute does not mirror"
            );
        }
        other => panic!("expected SDF source, got {other:?}"),
    }

    let mat = &bundle.materials["BruteHide"];
    let mut cache = PipelineCache::new();
    let compiled = bundle.assets["HornedBrute"]
        .compile_with_pbr(Some(&mat.stack), mat.pbr_hints, &mut cache)
        .expect("horned brute pipeline must succeed");
    let glb = compiled.glb_bytes.expect("rigged brute must emit a GLB");
    assert!(glb.starts_with(b"glTF"));
    let _model = rndr_motion::Model::read(glb).expect("brute GLB must load");
}

#[test]
fn sdf_mirror_and_displace_syntax_lowers() {
    let src = r#"
        asset MirrorNoise {
            quality: draft
            sdf union sphere { x: 0.35 y: 0.0 z: 0.0 radius: 0.18 mirror: x }
            sdf smooth_union capsule { x: 0.0 y: -0.2 z: 0.0 ex: 0.0 ey: 0.4 ez: 0.0 thickness: 0.08 rx: 12 blend: 0.04 }
            displace fbm { amplitude: 0.01 frequency: 4.0 octaves: 2 seed: 2 }
        }
    "#;
    let bundle = rndr_script::compile_source(src).expect("mirror/displace asset must compile");
    match &bundle.assets["MirrorNoise"].recipe.source {
        rndr_pipeline::GeometrySource::Sdf { field, .. } => {
            assert_eq!(field.nodes[0].mirror, rndr_pipeline::SdfMirror::X);
            assert_eq!(field.displacements.len(), 1);
            assert!(field.evaluate(rndr_motion::glam::Vec3::new(-0.35, 0.0, 0.0)) < 0.0);
        }
        other => panic!("expected SDF source, got {other:?}"),
    }
}

#[test]
fn cinematic_quality_exports_named_detail_maps_with_tiny_overrides() {
    let src = r##"
        material Hide {
            preset: organic_creature_hide
            primary_color: "#8a8174"
        }
        asset TinyCinematic {
            quality: cinematic
            material: "Hide"
            voxel_size: 0.12
            retopo_triangles: 80
            uv_atlas: 64
            bake_size: 32
            ao_samples: 4
            supersample: 1
            tile_size: 8
            export_maps: true
            sdf union sphere { x: 0.0 y: 0.5 z: 0.0 radius: 0.4 }
        }
    "##;
    let bundle = rndr_script::compile_source(src).expect("cinematic asset must compile");
    let asset = &bundle.assets["TinyCinematic"];
    assert!(asset.export_maps);
    assert_eq!(asset.recipe.bake.texture_width, 32);
    assert_eq!(asset.recipe.retopo.target_triangles, 80);
    assert!(asset.recipe.bake.export_detail_maps);
    let mut cache = PipelineCache::new();
    let compiled = asset
        .compile(None, &mut cache)
        .expect("tiny cinematic pipeline must succeed");
    let maps = compiled
        .detail_maps
        .as_ref()
        .expect("cinematic compile must retain detail maps");
    assert_eq!(maps.width, 32);
    assert_eq!(maps.cavity_channel().len(), 32 * 32);
    let glb = compiled.glb_bytes.expect("cinematic asset must emit GLB");
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
    assert!(json.contains("rndr_bake_maps"));
    assert!(json.contains("rndr_cavity"));
    assert!(json.contains("rndr_curvature"));
    assert!(json.contains("rndr_displacement"));
    let _model = rndr_motion::Model::read(glb).expect("Model::read must load cinematic GLB");
}

#[test]
fn existing_quality_tiers_keep_their_bake_defaults() {
    let src = r##"
        asset DraftProp {
            quality: draft
            sdf union sphere { radius: 0.3 }
        }
        asset UltraProp {
            quality: ultra
            sdf union sphere { radius: 0.3 }
        }
    "##;
    let bundle = rndr_script::compile_source(src).expect("legacy tiers must compile");
    let draft = &bundle.assets["DraftProp"];
    assert_eq!(draft.recipe.bake.texture_width, 64);
    assert_eq!(draft.recipe.retopo.target_triangles, 600);
    assert!(!draft.recipe.bake.export_detail_maps);
    let ultra = &bundle.assets["UltraProp"];
    assert_eq!(ultra.recipe.bake.texture_width, 1024);
    assert_eq!(ultra.recipe.retopo.target_triangles, 10000);
    assert!(!ultra.recipe.bake.export_detail_maps);
}

#[test]
fn weathered_hammer_chain_wrap_and_torn_cloth_compile() {
    let src = r##"
        material HammerIron { preset: forged_steel primary_color: "#3a3d42" }
        material ChainIron { preset: forged_steel primary_color: "#4a453c" }
        material WrapCloth { preset: velvet_cloth primary_color: "#2a2420" }
        asset SkullWarHammer {
            quality: draft
            material: "HammerIron"
            retopo_triangles: 0
            bake_size: 64
            ao_samples: 4
            part "Haft" cylinder { radius: 0.040 height: 0.98 segments: 16 y: 0.49 }
            part "Head" box { parent: "Haft" y: 0.52 width: 0.40 height: 0.18 depth: 0.16 bevel: 0.024 subdivide: 2 }
            modifier weather { chip: 0.34 dent: 0.20 rough: 0.0024 seed: 17 }
            modifier carve { pattern: skull mode: emboss x: 0.0 y: 1.01 z: 0.08 extent: 0.13 strength: 0.028 }
        }
        asset ForearmChainWrap {
            quality: draft
            material: "ChainIron"
            retopo_triangles: 0
            bake_size: 64
            ao_samples: 4
            part "Forearm" cylinder { radius: 0.11 height: 0.62 segments: 20 y: 0.31 }
            chain "Wrap" links { wrap: "Forearm" turns: 3.0 size: 0.078 thickness: 0.013 twist: 90 hang: 0.22 }
        }
        asset TornLoincloth {
            quality: draft
            material: "WrapCloth"
            rig: biped
            retopo_triangles: 0
            bake_size: 32
            ao_samples: 4
            part "Belt" box { width: 0.40 height: 0.055 depth: 0.10 y: 0.02 }
            cloth "Loincloth" on "Pelvis" { cols: 16 rows: 20 width: 0.38 height: 0.62 ragged: 0.82 holes: 0.24 seed: 9 }
        }
    "##;
    let bundle = rndr_script::compile_source(src).expect("hard-surface DSL should compile");
    let mut cache = PipelineCache::new();
    for name in ["SkullWarHammer", "ForearmChainWrap", "TornLoincloth"] {
        let asset = &bundle.assets[name];
        let mat = asset
            .material_ref
            .as_deref()
            .and_then(|m| bundle.materials.get(m));
        let compiled = asset
            .compile_with_pbr(
                mat.map(|m| &m.stack),
                mat.map(|m| m.pbr_hints).unwrap_or_default(),
                &mut cache,
            )
            .unwrap_or_else(|e| panic!("asset '{name}' failed to compile: {e}"));
        let glb = compiled
            .glb_bytes
            .as_ref()
            .unwrap_or_else(|| panic!("asset '{name}' must emit GLB bytes"));
        assert!(glb.starts_with(b"glTF"), "{name} GLB magic");
        rndr_motion::Model::read(glb.clone())
            .unwrap_or_else(|e| panic!("Model::read failed on '{name}.glb': {e}"));
    }
    assert!(bundle.assets["ForearmChainWrap"].cloths.is_empty());
    assert_eq!(bundle.assets["TornLoincloth"].cloths[0].ragged, 0.82);
}

#[test]
fn relative_stroke_alpha_resolves_for_glb_export() {
    let dir = std::env::temp_dir().join(format!("rndr-script-alpha-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let png = dir.join("mask.png");
    // 1x1 grayscale PNG.
    std::fs::write(
        &png,
        [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00,
            0x00, 0x3A, 0x7E, 0x9B, 0x55, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, 0x33, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ],
    )
    .expect("write alpha png");
    let src = r#"
        asset StrokeMask {
            quality: draft
            retopo_triangles: 0
            bake_size: 32
            poly cylinder { radius: 0.2 height: 0.4 }
            stroke clay {
                radius: 0.08 strength: 0.1 alpha: image alpha_path: "mask.png"
                pt 0.0 0.1 0.2
                pt 0.0 0.2 0.2
            }
        }
    "#;
    let mut unresolved = rndr_script::compile_source(src).expect("stroke asset compiles");
    let mut cache = PipelineCache::new();
    assert!(
        unresolved.assets["StrokeMask"]
            .compile(None, &mut cache)
            .is_err(),
        "relative alpha paths must fail until they are resolved beside the .gr file"
    );
    unresolved.resolve_paths(&dir.join("scene.gr"));
    let mut cache = PipelineCache::new();
    let compiled = unresolved.assets["StrokeMask"]
        .compile(None, &mut cache)
        .expect("resolved alpha path must export");
    assert!(compiled.glb_bytes.expect("glb").starts_with(b"glTF"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_displacement_range_is_kept_on_the_recipe() {
    let src = r#"
        asset DispRange {
            quality: draft
            retopo_triangles: 40
            bake_size: 32
            export_maps: true
            displacement_range: 0.25
            sdf union sphere { radius: 0.3 }
        }
    "#;
    let bundle = rndr_script::compile_source(src).expect("displacement asset compiles");
    assert_eq!(
        bundle.assets["DispRange"].recipe.bake.displacement_range,
        0.25
    );
    let custom = bundle.assets["DispRange"].recipe.bake.displacement_range;
    assert_eq!(
        rndr_script::displacement_encode_range(custom, 0.01),
        0.25,
        "exported displacement sidecars must use the custom range"
    );
    assert_eq!(rndr_script::displacement_encode_range(0.0, 0.01), 0.01);
}

#[test]
fn unknown_chain_wrap_is_an_error() {
    let src = r#"
        asset BadWrap {
            quality: draft
            retopo_triangles: 0
            part "Forearm" cylinder { radius: 0.07 height: 0.42 }
            chain "Wrap" links { wrap: "Forearmm" turns: 2.0 size: 0.03 thickness: 0.006 }
        }
    "#;
    let bundle = rndr_script::compile_source(src);
    let err = match bundle {
        Ok(bundle) => {
            let mut cache = PipelineCache::new();
            bundle.assets["BadWrap"]
                .compile(None, &mut cache)
                .expect_err("misspelled wrap must fail")
                .to_string()
        }
        Err(err) => err.to_string(),
    };
    assert!(
        err.contains("Forearmm") || err.contains("wrap"),
        "unknown wrap should name the missing target, got {err}"
    );
}

#[test]
fn torn_cloth_inherits_the_attached_bone_transform() {
    let src = r#"
        asset TornLoincloth {
            quality: draft
            rig: biped
            retopo_triangles: 0
            bake_size: 32
            poly grid { cols: 6 rows: 6 sx: 0.3 sz: 0.4 }
            cloth "Loincloth" on "Pelvis" { cols: 6 rows: 6 width: 0.3 height: 0.4 ragged: 0.7 holes: 0.1 seed: 3 }
        }
    "#;
    let bundle = rndr_script::compile_source(src).expect("torn cloth compiles");
    let mut cache = PipelineCache::new();
    let compiled = bundle.assets["TornLoincloth"]
        .compile(None, &mut cache)
        .expect("torn cloth bakes");
    let max_y = compiled
        .high_poly
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_y > 0.7,
        "torn cloth attached to Pelvis should sit near the pelvis, max_y={max_y}"
    );
}

#[test]
fn dress_multires_subdivision_respects_the_memory_guard() {
    let src = r#"
        asset Guarded {
            quality: draft
            retopo_triangles: 0
            subdivision_levels: 8
            poly box { width: 0.4 height: 0.4 depth: 0.4 }
            stroke clay {
                radius: 0.08 strength: 0.05
                pt 0.0 0.1 0.2
            }
            modifier weather { chip: 0.1 dent: 0.05 rough: 0.001 seed: 1 }
        }
    "#;
    let err = match rndr_script::compile_source(src) {
        Ok(bundle) => {
            let mut cache = PipelineCache::new();
            bundle.assets["Guarded"]
                .compile(None, &mut cache)
                .expect_err("eight dress-path subdivision levels must hit the vertex budget")
                .to_string()
        }
        Err(err) => err.to_string(),
    };
    assert!(
        err.contains("vertex budget"),
        "subdivision guard should surface, got {err}"
    );
}
