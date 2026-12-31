//! The mannequin example: meshes without folds, transferred weights that serve the garments
//! better than copied ones, and matched passes. The example itself runs the whole motion.

use symplect3d::backend::CpuRayonBackend;
use symplect3d::cloth::count_self_intersections;
use symplect3d::qa::QaReport;
use symplect3d::render::{try_render_dual, RenderConfig, Scene};

#[path = "../examples/dressed_mannequin.rs"]
#[allow(dead_code)]
mod dressed_mannequin;

use dressed_mannequin::{trunk_on_sleeves, Mannequin, Paint, Pose, Take};

#[test]
fn transferred_weights_serve_the_garments_better_than_copied_ones() {
    let mannequin = Mannequin::new().unwrap();
    let [skirt, jacket] = &mannequin.garments;
    for shape in [&mannequin.body, &skirt.shape, &jacket.shape] {
        let crossings = count_self_intersections(&shape.positions, &shape.triangles);
        assert_eq!(crossings, Ok(0));
    }
    for garment in &mannequin.garments {
        assert!(garment.copied.matched.iter().all(|&m| m));
        let matched = garment.transferred.matched.iter().filter(|&&m| m).count();
        assert!(matched > 0 && matched < garment.shape.positions.len());
        for row in garment.transferred.weights.influences() {
            assert!(row.iter().all(|e| e.1.is_finite() && e.1 >= 0.0));
            assert!((row.iter().map(|e| e.1).sum::<f64>() - 1.0).abs() < 1e-9);
        }
    }
    let [copied, transferred] = [&jacket.copied, &jacket.transferred]
        .map(|result| trunk_on_sleeves(jacket, &result.weights));
    assert!(transferred.0 < copied.0, "{transferred:?} {copied:?}");
    assert!(4 * transferred.1 < copied.1, "{transferred:?} {copied:?}");

    let take = |pose| Take::new(&mannequin, pose, 1).unwrap();
    let raised = take(Pose::ArmsRaised);
    let apart = take(Pose::LegsApart);
    // The jacket when the arms go up, and the skirt when the legs go apart.
    let [copied, transferred, _] = raised.stretch.map(|s| s[1]);
    assert!(3.0 * transferred < copied, "{transferred} {copied}");
    let [copied, transferred, _] = apart.stretch.map(|s| s[0]);
    assert!(10.0 * transferred < copied, "{transferred} {copied}");

    let cfg = RenderConfig {
        width: 128,
        height: 48,
        frame: 0,
        fps: 30,
        samples: 1,
    };
    for take in [raised, apart] {
        assert_eq!((take.crossings[2], take.pin_error), (0, 0.0));
        let mut pictures = Vec::new();
        for paint in [Paint::Fabric, Paint::Weights, Paint::Matched] {
            let stage = take.stage(&mannequin, paint, 128.0 / 48.0).unwrap();
            // Counted in the meshes of the picture.
            assert_eq!(stage.crossings(2).unwrap(), 0);
            let pair = try_render_dual(&stage, &CpuRayonBackend::new(), cfg).unwrap();
            let qa = QaReport::evaluate(stage.name(), 0, &pair);
            assert!(qa.pass, "{qa:?}");
            pictures.push(pair);
        }
        // The colours change nothing but Beauty.
        assert!(pictures.iter().all(|p| p.clay.rgb == pictures[0].clay.rgb));
        assert!(pictures[1].beauty.rgb != pictures[0].beauty.rgb);
        assert!(pictures[2].beauty.rgb != pictures[1].beauty.rgb);
    }
}
