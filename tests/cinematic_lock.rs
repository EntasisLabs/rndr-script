//! Exercise the real CLI in a different process and working directory.
#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

#[test]
fn cinematic_build_waits_for_the_other_process_to_release_its_lock() {
    let home = std::env::temp_dir().join(format!("rndr-bake-test-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let dir = home.join(".rndr-script");
    fs::create_dir(&dir).unwrap();
    let lock = fs::File::create_new(dir.join("cinematic-bake.lock")).unwrap();
    lock.lock().unwrap();
    fs::write(
        home.join("tiny.gr"),
        r#"
        asset Tiny {
            quality: cinematic
            voxel_size: 0.12
            retopo_triangles: 80
            uv_atlas: 64
            bake_size: 32
            ao_samples: 4
            sdf union sphere { x: 0.0 y: 0.5 z: 0.0 radius: 0.4 }
        }
    "#,
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_rndr-script"))
        .env("HOME", &home)
        .current_dir(&home)
        .args(["build", "tiny.gr", "--out", "out"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut log = BufReader::new(child.stderr.take().unwrap());
    let waiting = (&mut log)
        .lines()
        .map_while(Result::ok)
        .any(|line| line.contains("Waiting for the current cinematic bake"));
    assert!(waiting);
    assert!(child.try_wait().unwrap().is_none());
    drop(lock);
    assert!(child.wait().unwrap().success());
    assert!(home.join("out/Tiny.glb").is_file());
    fs::remove_dir_all(home).unwrap();
}
