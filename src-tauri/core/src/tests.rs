//! End-to-end checks against the synthetic fixtures in `../testdata`.

use crate::dng::DngFile;
use crate::exifcmp;
use crate::model::*;
use crate::pipeline;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn testdata() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("testdata")
}

fn fixture(name: &str) -> PathBuf {
    testdata().join(name)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dngopt-test-{}-{}",
        tag,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parses_layouts() {
    let pair = DngFile::open(&fixture("pair_match.DNG")).unwrap();
    assert_eq!(pair.preview_dims(), Some((400, 300)));
    assert_eq!((pair.target_w, pair.target_h), (1200, 900));
    assert_eq!((pair.raw.width, pair.raw.height), (1200, 900));

    let ifd0 = DngFile::open(&fixture("ifd0preview.DNG")).unwrap();
    assert_eq!(ifd0.preview_dims(), Some((400, 300)));
    assert!(matches!(ifd0.preview.as_ref().unwrap().slot, crate::dng::Slot::Ifd0));

    let none = DngFile::open(&fixture("nopreview.DNG")).unwrap();
    assert!(none.preview.is_none());

    let rgb = DngFile::open(&fixture("uncompressed.DNG")).unwrap();
    let img = rgb.read_preview_rgb().unwrap();
    assert_eq!((img.width(), img.height()), (400, 300));
}

#[test]
fn compares_exif() {
    let matched = exifcmp::compare(
        &fixture("pair_match.DNG"),
        &fixture("pair_match.JPG"),
        0,
    )
    .unwrap();
    assert!(matched.is_match, "expected a match, got {matched:?}");
    assert_eq!(matched.model.as_deref(), Some("TestCam X1"));

    let mismatch = exifcmp::compare(
        &fixture("pair_mismatch.DNG"),
        &fixture("pair_mismatch.JPG"),
        0,
    )
    .unwrap();
    assert!(!mismatch.is_match);
}

#[test]
fn plans_actions() {
    let opts = Options::default();
    let analysis = pipeline::analyze(
        &testdata(),
        &opts,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let by_stem = |stem: &str| {
        analysis
            .items
            .iter()
            .find(|i| i.stem.eq_ignore_ascii_case(stem))
            .unwrap_or_else(|| panic!("missing {stem}"))
    };
    assert_eq!(analysis.items.len(), 8);
    assert_eq!(by_stem("pair_match").action, "embed");
    assert_eq!(by_stem("pair_small").action, "embed");
    assert_eq!(by_stem("pair_mismatch").action, "upscale");
    assert!(!by_stem("pair_mismatch").exif.as_ref().unwrap().is_match);
    assert_eq!(by_stem("nojpg").action, "upscale");
    assert_eq!(by_stem("fullpreview").action, "delete");
    assert_eq!(by_stem("nopreview").action, "skip");
    assert_eq!(by_stem("ifd0preview").action, "upscale");
    assert_eq!(by_stem("uncompressed").action, "upscale");
    assert_eq!(analysis.summary.matched, 3);
    assert_eq!(analysis.summary.rebuild, 6);
}

#[test]
fn embeds_jpg_preview_and_deletes_jpg() {
    let dir = temp_dir("embed");
    let dng_src = fixture("pair_match.DNG");
    let jpg_src = fixture("pair_match.JPG");
    let dng = dir.join("pair_match.DNG");
    let jpg = dir.join("pair_match.JPG");
    fs::copy(&dng_src, &dng).unwrap();
    fs::copy(&jpg_src, &jpg).unwrap();

    let before = DngFile::open(&dng).unwrap();
    let raw_offset = before.raw.ifd.offset;

    let selected = SelectedItem {
        id: "pair_match".to_string(),
        dng_path: dng.to_string_lossy().to_string(),
        jpg_path: Some(jpg.to_string_lossy().to_string()),
        action: "embed".to_string(),
    };
    let opts = Options {
        delete_mode: "permanent".to_string(),
        backup: false,
        ..Options::default()
    };
    let report = pipeline::execute(&[selected], &opts, &AtomicBool::new(false), |_| {});
    assert_eq!(report.ok, 1, "report: {report:?}");
    assert!(!jpg.exists(), "JPG should be deleted");

    let after = DngFile::open(&dng).unwrap();
    assert_eq!(after.preview_dims(), Some((1200, 900)));
    assert_eq!(after.raw.ifd.offset, raw_offset, "raw structure must not move");
    assert_eq!(after.orientation, 1);

    let stream = after.read_preview_stream().unwrap();
    assert_eq!(&stream[..2], &[0xFF, 0xD8]);
    let img = crate::jpeg::decode(&stream).unwrap();
    assert_eq!((img.width(), img.height()), (1200, 900));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn upscales_embedded_preview() {
    let dir = temp_dir("upscale");
    let dng = dir.join("nojpg.DNG");
    fs::copy(fixture("nojpg.DNG"), &dng).unwrap();
    let before = DngFile::open(&dng).unwrap();
    let raw_offset = before.raw.ifd.offset;

    let selected = SelectedItem {
        id: "nojpg".to_string(),
        dng_path: dng.to_string_lossy().to_string(),
        jpg_path: None,
        action: "upscale".to_string(),
    };
    let opts = Options {
        backup: false,
        ..Options::default()
    };
    let report = pipeline::execute(&[selected], &opts, &AtomicBool::new(false), |_| {});
    assert_eq!(report.ok, 1, "report: {report:?}");

    let after = DngFile::open(&dng).unwrap();
    assert_eq!(after.preview_dims(), Some((1200, 900)));
    assert_eq!(after.raw.ifd.offset, raw_offset);
    let img = crate::jpeg::decode(&after.read_preview_stream().unwrap()).unwrap();
    assert_eq!((img.width(), img.height()), (1200, 900));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn relocates_ifd0_preview() {
    let dir = temp_dir("ifd0");
    let dng = dir.join("ifd0preview.DNG");
    fs::copy(fixture("ifd0preview.DNG"), &dng).unwrap();
    let before = DngFile::open(&dng).unwrap();
    let old_ifd0 = before.ifd0.offset;
    let raw_offset = before.raw.ifd.offset;

    let selected = SelectedItem {
        id: "ifd0".to_string(),
        dng_path: dng.to_string_lossy().to_string(),
        jpg_path: None,
        action: "upscale".to_string(),
    };
    let opts = Options {
        backup: false,
        ..Options::default()
    };
    let report = pipeline::execute(&[selected], &opts, &AtomicBool::new(false), |_| {});
    assert_eq!(report.ok, 1, "report: {report:?}");

    let after = DngFile::open(&dng).unwrap();
    assert_eq!(after.preview_dims(), Some((1200, 900)));
    assert_ne!(after.ifd0.offset, old_ifd0, "IFD0 must have moved");
    assert_eq!(after.raw.ifd.offset, raw_offset, "raw must stay in place");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pairs_only_within_same_directory() {
    let dir = temp_dir("pairing");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::copy(fixture("pair_match.DNG"), dir.join("a.DNG")).unwrap();
    fs::copy(fixture("pair_match.DNG"), sub.join("a.DNG")).unwrap();
    fs::copy(fixture("pair_match.JPG"), sub.join("a.JPG")).unwrap();

    let flat = pipeline::analyze(&dir, &Options::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(flat.items.len(), 1, "non-recursive scan");
    assert!(
        flat.items[0].jpg_path.is_none(),
        "a JPG in a subfolder must not pair with a DNG in the root"
    );

    let opts = Options {
        recursive: true,
        ..Options::default()
    };
    let deep = pipeline::analyze(&dir, &opts, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(deep.items.len(), 2);
    let nested = deep
        .items
        .iter()
        .find(|i| i.dng_path.contains("sub"))
        .unwrap();
    assert!(nested.jpg_path.is_some());
    assert!(nested.exif.as_ref().map(|e| e.is_match).unwrap_or(false));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keeps_full_resolution_preview_and_only_deletes_jpg() {
    let dir = temp_dir("fullpreview-small-jpg");
    fs::copy(fixture("fullpreview.DNG"), dir.join("b.DNG")).unwrap();
    // 600×450 JPG with matching EXIF; the preview is already 1200×900.
    fs::copy(fixture("pair_small.JPG"), dir.join("b.JPG")).unwrap();
    let analysis = pipeline::analyze(&dir, &Options::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(analysis.items[0].action, "delete");

    let selected = SelectedItem {
        id: "b".to_string(),
        dng_path: dir.join("b.DNG").to_string_lossy().to_string(),
        jpg_path: Some(dir.join("b.JPG").to_string_lossy().to_string()),
        action: "delete".to_string(),
    };
    let opts = Options {
        delete_mode: "permanent".to_string(),
        backup: false,
        ..Options::default()
    };
    let report = pipeline::execute(&[selected], &opts, &AtomicBool::new(false), |_| {});
    assert_eq!(report.ok, 1, "report: {report:?}");
    assert!(!dir.join("b.JPG").exists());
    let after = DngFile::open(&dir.join("b.DNG")).unwrap();
    assert_eq!(after.preview_dims(), Some((1200, 900)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keeps_jpg_when_exif_differs() {
    let dir = temp_dir("mismatch");
    let dng = dir.join("pair_mismatch.DNG");
    let jpg = dir.join("pair_mismatch.JPG");
    fs::copy(fixture("pair_mismatch.DNG"), &dng).unwrap();
    fs::copy(fixture("pair_mismatch.JPG"), &jpg).unwrap();

    let selected = SelectedItem {
        id: "mismatch".to_string(),
        dng_path: dng.to_string_lossy().to_string(),
        jpg_path: Some(jpg.to_string_lossy().to_string()),
        action: "upscale".to_string(),
    };
    let opts = Options {
        backup: false,
        ..Options::default()
    };
    pipeline::execute(&[selected], &opts, &AtomicBool::new(false), |_| {});
    assert!(jpg.exists(), "a mismatching JPG must be kept");
    let after = DngFile::open(&dng).unwrap();
    assert_eq!(after.preview_dims(), Some((1200, 900)));
    let _ = fs::remove_dir_all(&dir);
}
