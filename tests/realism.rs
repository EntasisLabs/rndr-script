//! Signs, surfaces, lights, people and rain: what makes a `scene3d` look like a photograph.

use rndr_motion::glam::Vec3;
use rndr_motion::{Face, Scene3d};
use rndr_script::Bundle;

const STREET: &str = r##"
    canvas3d Sign {
        width: 100.0
        height: 60.0
        resolution: 2.0
        background: "#200010"
        rect 10.0 10.0 80.0 40.0 { color: "#ff2060" neon: 3.0 }
    }
    character Kenji { preset: simple man: 1.0 }
    scene3d Street {
        floor: none
        camera { yaw: 0.0 pitch: 0.2 distance: 8.0 fov: 45.0 ty: 1.0 }
        mirror { strength: 1.0 }
        object "Road" cube { y: -0.05 sx: 8.0 sy: 0.1 sz: 8.0 surface: asphalt wetness: 0.8 }
        object "Neon" cube {
            y: 2.0 z: -2.0 sx: 1.0 sy: 0.6 sz: 0.1
            canvas: "Sign" glow: 2.5 cast_light: 3.0
        }
        place_character "Whole" "Kenji" at -1.0 0.0 0.0 { pose: rest }
        place_character "Half" "Kenji" at 1.0 0.0 0.0 { pose: rest scale: 0.5 ry: 90.0 }
    }
"##;

fn compile(source: &str) -> Bundle {
    rndr_script::compile_source(source).expect("it should compile")
}

fn build(bundle: &Bundle, name: &str) -> Scene3d {
    bundle.scenes3d[name]
        .build_render_scene(0.0, &bundle.materials, &bundle.characters, &bundle.assets)
        .expect("it should build")
}

#[test]
fn a_sign_glows_and_lights_the_street() {
    let bundle = compile(STREET);
    let scene = build(&bundle, "Street");
    let sign = &scene.cubes[1];
    assert_eq!(sign.look.glow, 2.5, "lamps are brighter than white paper");
    let paint = &sign.surface_paint[&Face::Front];
    assert_eq!((paint.width(), paint.height()), (200, 120));
    assert!(!sign.surface_paint.contains_key(&Face::Back));
    let [light] = &scene.lights[..] else {
        panic!("one sign, one light, not {}", scene.lights.len());
    };
    assert!(
        light.position.z > sign.position.z,
        "it shines out of its face"
    );
    assert!(
        light.color.r > light.color.g,
        "in the colour of the artwork"
    );
}

#[test]
fn a_still_only_bakes_what_its_camera_sees() {
    let bundle = compile(STREET);
    let all = build(&bundle, "Street");
    let still = bundle.scenes3d["Street"]
        .build_still(
            0.0,
            360,
            &bundle.materials,
            &bundle.characters,
            &bundle.assets,
        )
        .unwrap();
    assert_eq!(all.cubes[0].surface_paint.len(), 6);
    let road = &still.cubes[0].surface_paint;
    assert!(road.contains_key(&Face::Top));
    assert!(!road.contains_key(&Face::Back), "nobody sees it");
    // Its underside faces away from the mirrored camera as well, once that is above it.
    assert!(road[&Face::Top].width() <= all.cubes[0].surface_paint[&Face::Top].width());
}

#[test]
fn a_placed_person_turns_and_shrinks_as_a_whole() {
    let bundle = compile(STREET);
    let scene = build(&bundle, "Street");
    let bones = (scene.cubes.len() - 2) / 2;
    let (whole, half) = scene.cubes[2..].split_at(bones);
    let from = |foot: Vec3| move |cube: &rndr_motion::Cube| cube.position - foot;
    let mut moved = 0;
    for (one, other) in whole.iter().zip(half) {
        let one = from(Vec3::new(-1.0, 0.0, 0.0))(one);
        let other = from(Vec3::new(1.0, 0.0, 0.0))(other);
        // A quarter turn takes z to x, and x to -z.
        let expected = Vec3::new(one.z, one.y, -one.x) * 0.5;
        assert!(other.abs_diff_eq(expected, 1e-3), "{other} for {expected}");
        moved += usize::from(one.length() > 0.1);
    }
    assert!(moved > 5, "a body has more than one bone");
}

#[test]
fn people_hold_umbrellas_when_told_to() {
    let with = STREET.replace("pose: rest }", "pose: walk umbrella: \"#ff0000\" }");
    let plain = build(&compile(STREET), "Street").cubes.len();
    let held = build(&compile(&with), "Street").cubes.len();
    assert!(held > plain, "{held} > {plain}");

    let resting = STREET.replace("pose: rest }", "pose: rest umbrella: \"#ff0000\" }");
    let error = rndr_script::compile_source(&resting).unwrap_err();
    assert!(error.to_string().contains("umbrella"), "{error}");
}

#[test]
fn no_more_lights_than_can_shine() {
    let lamps: String = (0..50)
        .map(|n| format!("light \"L{n}\" point at {n}.0 2.0 0.0 {{ intensity: 2.0 }}\n"))
        .collect();
    let source = format!("scene3d Lamps {{ object \"O\" cube {{ sx: 1.0 }}\n{lamps} }}");
    let bundle = compile(&source);
    assert_eq!(build(&bundle, "Lamps").lights.len(), 32);
    let warnings = rndr_script::lint::warnings(&bundle);
    assert!(warnings.iter().any(|w| w.contains("50 local lights")));
}

#[test]
fn check_points_at_what_does_nothing() {
    let bundle = compile(
        r##"
        material Oak { preset: aged_wood }
        scene3d Room {
            object "Table" cube { material: "Oak" color: "#ff0000" }
            object "Cup" sphere { wetness: 0.5 }
        }
    "##,
    );
    let warnings = rndr_script::lint::warnings(&bundle).join("\n");
    assert!(warnings.contains("`color` does nothing"), "{warnings}");
    assert!(warnings.contains("object 'Cup'"), "{warnings}");
    assert!(rndr_script::lint::warnings(&compile(STREET)).is_empty());
}

#[test]
fn says_which_canvas_or_object_is_wrong() {
    let missing = STREET.replace("canvas: \"Sign\"", "canvas: \"Sing\"");
    let error = rndr_script::compile_source(&missing).unwrap_err();
    assert!(
        error.to_string().contains("unknown canvas3d 'Sing'"),
        "{error}"
    );
}

#[test]
fn exported_signs_glow_too() {
    let bundle = compile(STREET);
    let glb = bundle.scenes3d["Street"]
        .to_glb(0.0, &bundle.materials, &bundle.characters, &bundle.assets)
        .unwrap();
    let length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let root: serde_json::Value = serde_json::from_slice(&glb[20..20 + length]).unwrap();
    let shines = |material: &serde_json::Value| {
        material.get("emissiveTexture").is_some()
            && material["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"] == 2.5
    };
    let materials = root["materials"].as_array().unwrap();
    assert!(materials.iter().any(shines), "a sign without its light");
    rndr_motion::Model::read(glb).expect("the engine reads it back");
}

#[test]
fn the_tokyo_scenes_compile() {
    for (name, source) in [
        (
            "ShinjukuRain",
            include_str!("../examples/tokyo/shinjuku_rain.gr"),
        ),
        (
            "ShinjukuCloseup",
            include_str!("../examples/tokyo/shinjuku_closeup.gr"),
        ),
        ("TokyoBay", include_str!("../examples/tokyo/tokyo_bay.gr")),
    ] {
        assert!(compile(source).scenes3d.contains_key(name), "{name}");
    }
}
