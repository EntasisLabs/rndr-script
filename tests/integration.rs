use rndr_animation::{AnimationPlugin, AnimationStage};
use rndr_canvas::SceneIndex;
use rndr_core::Sim;
use rndr_space::{SpacePlugin, SpaceView};

const STUDIO: &str = include_str!("../examples/studio.gr");

#[test]
fn syntax_catalog_prechecks_with_zero_errors_and_zero_warnings() {
    let (catalog, warnings) = rndr_dsl::syntax_catalog().expect("syntax.gr must compile");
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
        "cutscene",
        "game",
        "character",
        "surface",
    ] {
        assert!(
            catalog.syntax(kw).is_some(),
            "missing syntax declaration '{kw}'"
        );
    }
}

#[test]
fn studio_showcase_compiles_ext_ir_and_lowers_all_11_capabilities() {
    let ir = rndr_dsl::emit_ext_ir(STUDIO).expect("ext-ir emission must succeed");
    assert_eq!(ir["$ir"], "grapheme-ext/1");

    let bundle = rndr_dsl::compile_source(STUDIO).expect("studio.gr must compile and lower");
    assert_eq!(bundle.total_declarations(), 13);

    // 1. Screen -> mounts headlessly into rndr_core::App + UiPlugin + ViewBindings
    let screen = &bundle.screens["Studio"];
    assert_eq!(screen.window.title, "rndr Unified Studio");
    assert!(screen.glass);
    assert_eq!(screen.embeds.len(), 9);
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

    // 7. Scene3d -> evaluates Scene3d across keyframed timeline
    let s3d = &bundle.scenes3d["HeroStage"];
    let f0 = s3d.scene_at(0.0);
    let f60 = s3d.scene_at(60.0);
    assert_eq!(f0.cubes.len(), 2);
    assert_eq!(f60.cubes.len(), 2);
    assert!(
        (f60.cubes[1].position[1] - f0.cubes[1].position[1]).abs() > 0.5,
        "orb keyframe must animate Y position between frame 0 and frame 60"
    );

    // 8. Cutscene -> spawns into Sim + AnimationPlugin + AnimationStage and paints draws
    let cs = &bundle.cutscenes["Intro"];
    let mut anim_sim = Sim::new();
    anim_sim.app.add_plugin(AnimationPlugin);
    let entity = AnimationStage::spawn(anim_sim.world(), cs.cutscene.clone());
    let painted = rndr_paint::frame(&mut anim_sim.app);
    assert!(!painted.draws.is_empty());
    assert!(anim_sim.world().get::<AnimationStage>(entity).is_some());

    // 9. Game -> starts headless Play session with hero, pieces & rules
    let game = &bundle.games["CoinRush"];
    assert_eq!(game.hero_character.as_deref(), Some("Nix"));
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
}

#[test]
fn rejects_unknown_embed_target() {
    let bad = r#"
        screen Broken {
            embed chart "DoesNotExist"
        }
    "#;
    let err = rndr_dsl::compile_source(bad).unwrap_err();
    assert!(
        err.to_string()
            .contains("embeds unknown chart 'DoesNotExist'"),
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
    let err = rndr_dsl::compile_source(bad).unwrap_err();
    assert!(
        err.to_string().contains("unknown character 'Ghost'"),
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
    assert!(rndr_dsl::compile_source(bad).is_err());
}

#[test]
fn rejects_duplicate_vertex_ids_via_unique_constraint() {
    let bad = r#"
        graph Dup {
            vertex "a" "First"
            vertex "a" "Second"
        }
    "#;
    assert!(rndr_dsl::compile_source(bad).is_err());
}
