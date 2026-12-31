//! Runs the program on a copy of the demo.

use std::fs;
use std::path::Path;
use std::process::Command;

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn preview_writes_one_picture_for_each_scene_with_an_image() {
    // Cargo keeps this folder, so the pictures can be looked at after the test.
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("demo");
    let _ = fs::remove_dir_all(&folder);
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    copy(&demo, &folder);
    let _ = fs::remove_dir_all(folder.join("previews"));

    let output = Command::new(env!("CARGO_BIN_EXE_spector"))
        .arg("preview")
        .arg(&folder)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    for scene in ["start", "kitchen", "hallway", "cellar", "street"] {
        let preview = image::open(folder.join(format!("previews/{scene}.png"))).unwrap();
        assert_eq!(preview.height(), 22 * 16, "{scene}");
    }
}
