use rayon::ThreadPoolBuilder;
use std::f32::consts::FRAC_PI_2;
use symplect3d::glam::{DVec3, Vec3};
use symplect3d::mesh::TriangleMesh;
use symplect3d::skinning::{BonePose, Skeleton, SkinWeights, SkinningError as Error};

const REST: BonePose = BonePose::IDENTITY;

fn translated(translation: Vec3) -> BonePose {
    BonePose {
        translation,
        ..REST
    }
}

fn rig() -> Skeleton {
    Skeleton::new(
        vec![Some(2), Some(0), None],
        vec![
            BonePose {
                axis: Vec3::X,
                radians: 0.6,
                translation: Vec3::X,
            },
            BonePose {
                axis: Vec3::Y,
                radians: -0.3,
                translation: Vec3::Y,
            },
            REST,
        ],
    )
    .unwrap()
}

fn close(actual: Vec3, expected: Vec3) {
    assert!(
        (actual - expected).abs().max_element() <= 2e-6,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn bind_restores_model_space() {
    let rig = rig();
    let weights =
        SkinWeights::normalize(&rig, vec![vec![(1, 3.), (2, 2.)], vec![(0, 1.)]], 2).unwrap();
    let positions = [Vec3::new(-3., 0.25, 1.5), Vec3::Y];
    let normals = [Vec3::Y, Vec3::new(0.6, 0., 0.8)];
    let frame = rig
        .deform(rig.bind_pose(), &weights, &positions, &normals)
        .unwrap();
    for i in 0..2 {
        close(frame.positions[i], positions[i]);
        close(frame.normals[i], normals[i]);
    }
    let world = rig.forward_kinematics(rig.bind_pose()).unwrap();
    for (m, inverse) in world.iter().zip(rig.inverse_bind()) {
        close(
            inverse
                .transform_point3(m.transform_point3(DVec3::X))
                .as_vec3(),
            Vec3::X,
        );
    }

    // A large pivot must not add cancellation noise to an unmoved vertex.
    let distant = BonePose {
        axis: Vec3::new(1., 2., 3.),
        radians: 0.7,
        translation: Vec3::splat(1e16),
    };
    let rig = Skeleton::new(vec![None], vec![distant]).unwrap();
    let weights = SkinWeights::normalize(&rig, vec![vec![(0, 1.)]], 1).unwrap();
    let frame = rig
        .deform(&[distant], &weights, &[Vec3::X], &[Vec3::Y])
        .unwrap();
    assert_eq!(frame.positions, [Vec3::X]);
}

#[test]
fn root_motion_moves_every_bone_rigidly() {
    let rig = rig();
    let mut pose = rig.bind_pose().to_vec();
    pose[2] = BonePose {
        axis: Vec3::Z * 5.,
        radians: FRAC_PI_2,
        translation: Vec3::new(3., -4., 5.),
    };
    let weights = SkinWeights::normalize(
        &rig,
        vec![
            vec![(0, 1.)],
            vec![(1, 1.)],
            vec![(2, 1.)],
            vec![(2, 1.), (1, 3.), (0, 2.)],
        ],
        3,
    )
    .unwrap();
    let frame = rig
        .deform(&pose, &weights, &[Vec3::new(1., 2., 3.); 4], &[Vec3::X; 4])
        .unwrap();
    for i in 0..4 {
        close(frame.positions[i], Vec3::new(1., -3., 8.));
        close(frame.normals[i], Vec3::Y);
    }
}

#[test]
fn child_pivots_in_parent_space_before_blending() {
    let rig = Skeleton::new(vec![Some(1), None], vec![translated(Vec3::X), REST]).unwrap();
    let mut pose = rig.bind_pose().to_vec();
    pose[0].radians = FRAC_PI_2;
    let weights = SkinWeights::normalize(&rig, vec![vec![(0, 3.), (1, 1.)]], 2).unwrap();
    let frame = rig
        .deform(&pose, &weights, &[Vec3::X * 2.], &[Vec3::X])
        .unwrap();
    close(frame.positions[0], Vec3::new(1.25, 0.75, 0.));
    close(frame.normals[0], Vec3::new(1., 3., 0.).normalize());

    pose[1].radians = FRAC_PI_2;
    pose[1].translation = Vec3::new(3., -4., 5.);
    let world = rig.forward_kinematics(&pose).unwrap();
    close(world[0].translation.as_vec3(), Vec3::new(3., -3., 5.));
    let frame = rig
        .deform(&pose, &weights, &[Vec3::X * 2.], &[Vec3::X])
        .unwrap();
    close(frame.positions[0], Vec3::new(2.25, -2.75, 5.));
    close(frame.normals[0], Vec3::new(-3., 1., 0.).normalize());
}

#[test]
fn rejects_bad_hierarchies_and_transforms() {
    assert_eq!(
        Skeleton::new(vec![], vec![]).unwrap_err(),
        Error::EmptySkeleton
    );
    for parents in [vec![Some(0)], vec![None, Some(2), Some(1)]] {
        assert!(matches!(
            Skeleton::new(parents.clone(), vec![REST; parents.len()]),
            Err(Error::Cycle { .. })
        ));
    }
    assert_eq!(
        Skeleton::new(vec![Some(1)], vec![REST]).unwrap_err(),
        Error::ParentOutOfRange { bone: 0, parent: 1 }
    );
    assert!(matches!(
        rig().forward_kinematics(&[REST]),
        Err(Error::PoseCount { .. })
    ));
    for bad in [
        translated(Vec3::splat(f32::NAN)),
        BonePose {
            radians: f32::INFINITY,
            ..REST
        },
        BonePose {
            axis: Vec3::ZERO,
            ..REST
        },
        BonePose {
            axis: Vec3::splat(f32::NEG_INFINITY),
            ..REST
        },
    ] {
        assert_eq!(
            Skeleton::new(vec![None], vec![bad]).unwrap_err(),
            Error::InvalidTransform { bone: 0 }
        );
        assert_eq!(
            rig().forward_kinematics(&[REST, bad, REST]).unwrap_err(),
            Error::InvalidTransform { bone: 1 }
        );
    }
}

#[test]
fn rejects_invalid_weights_even_if_pruned() {
    let rig = rig();
    let normalize = |row| SkinWeights::normalize(&rig, vec![row], 1).unwrap_err();
    for w in [-1., f32::NAN, f32::INFINITY] {
        assert_eq!(
            normalize(vec![(1, 2.), (2, w)]),
            Error::InvalidWeight { vertex: 0, bone: 2 }
        );
    }
    for row in [vec![], vec![(1, 0.), (0, -0.)]] {
        assert_eq!(normalize(row), Error::ZeroWeightSum { vertex: 0 });
    }
    assert_eq!(
        normalize(vec![(0, 1.), (3, 0.)]),
        Error::BoneOutOfRange { vertex: 0, bone: 3 }
    );
    assert_eq!(
        normalize(vec![(0, 1.), (0, 2.)]),
        Error::DuplicateBone { vertex: 0, bone: 0 }
    );
    assert_eq!(
        SkinWeights::normalize(&rig, vec![], 0).unwrap_err(),
        Error::ZeroInfluenceLimit
    );
}

#[test]
fn top_weights_prefer_lower_indices_and_sum_to_one() {
    let rig = rig();
    let rows = vec![
        vec![(2, 3.), (1, 9.), (0, 3.)],
        vec![(0, 3.), (2, 3.), (1, 9.)],
    ];
    let limited = SkinWeights::normalize(&rig, rows, 2).unwrap();
    for row in limited.influences() {
        assert_eq!(row, &[(0, 0.25), (1, 0.75)]);
    }
    let rows = vec![
        vec![(1, f32::MAX), (2, f32::MAX), (0, f32::from_bits(1))],
        vec![(2, 1.), (1, 3.), (0, 7.)],
    ];
    let weights = SkinWeights::normalize(&rig, rows, 3).unwrap();
    for row in weights.influences() {
        assert_eq!(row.len(), 3);
        assert!(row.iter().all(|&(_, w)| w > 0. && w.is_finite()));
        assert_eq!(row.iter().map(|&(_, w)| w).sum::<f64>(), 1.);
    }
}

#[test]
fn rejects_mismatched_buffers_and_unrepresentable_vertices() {
    let rig = rig();
    let weights = SkinWeights::normalize(&rig, vec![vec![(2, 1.)]; 2], 1).unwrap();
    let deform = |p: &[Vec3], n: &[Vec3]| rig.deform(rig.bind_pose(), &weights, p, n).unwrap_err();
    assert!(matches!(
        deform(&[Vec3::X], &[Vec3::Y]),
        Error::VertexCount { .. }
    ));
    assert!(matches!(
        deform(&[Vec3::X; 2], &[Vec3::Y]),
        Error::VertexCount { .. }
    ));
    let smaller = Skeleton::new(vec![None], vec![REST]).unwrap();
    assert_eq!(
        smaller
            .deform(&[REST], &weights, &[Vec3::X; 2], &[Vec3::Y; 2])
            .unwrap_err(),
        Error::SkeletonSizeMismatch
    );
    for bad in [
        Vec3::ZERO,
        Vec3::splat(f32::NAN),
        Vec3::splat(f32::INFINITY),
    ] {
        assert_eq!(
            deform(&[Vec3::X; 2], &[Vec3::Y, bad]),
            Error::InvalidVertex { vertex: 1 }
        );
    }
    assert_eq!(
        deform(&[Vec3::splat(f32::NAN); 2], &[Vec3::Y; 2]),
        Error::InvalidVertex { vertex: 0 }
    );
    let limit = Vec3::X * 1e18;
    rig.deform(rig.bind_pose(), &weights, &[limit, -limit], &[Vec3::Y; 2])
        .unwrap();
    assert_eq!(
        deform(&[limit, -limit * 2.], &[Vec3::Y; 2]),
        Error::InvalidVertex { vertex: 1 }
    );
    let huge = Vec3::splat(f32::MAX);
    assert_eq!(
        rig.deform(
            &[REST, REST, translated(huge)],
            &weights,
            &[huge; 2],
            &[Vec3::Y; 2]
        )
        .unwrap_err(),
        Error::InvalidVertex { vertex: 0 }
    );
}

#[test]
fn identical_mesh_bytes_across_thread_counts() {
    let rig = rig();
    let mut pose = rig.bind_pose().to_vec();
    pose[0].radians = -0.75;
    pose[1].axis = Vec3::new(1., -3., 2.);
    pose[2].radians = 0.2;
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    let mut rows = Vec::new();
    for i in 0..1024 {
        let p = Vec3::new((i % 32) as f32, (i / 32) as f32, 0.);
        positions.extend([p, p + Vec3::X, p + Vec3::Y]);
        triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        rows.extend(vec![vec![(2, 0.25), (0, 1.), (1, (i % 7) as f32)]; 3]);
    }
    let normals = vec![Vec3::Z; positions.len()];
    let weights = SkinWeights::normalize(&rig, rows, 3).unwrap();
    let mut reference = None;
    for threads in [1, 2, 4, 8] {
        let pool = ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let frame = pool
            .install(|| rig.deform(&pose, &weights, &positions, &normals))
            .unwrap();
        let mesh = TriangleMesh::new(frame.positions, triangles.clone(), 1)
            .unwrap()
            .with_normals(frame.normals)
            .unwrap();
        let bytes: Vec<u8> = mesh
            .positions()
            .iter()
            .chain(mesh.normals())
            .flat_map(|v| v.to_array())
            .flat_map(f32::to_le_bytes)
            .chain(
                mesh.triangles()
                    .iter()
                    .flatten()
                    .flat_map(|i| i.to_le_bytes()),
            )
            .collect();
        let hash = crc32fast::hash(&bytes);
        println!("{threads} threads: {} bytes, CRC32 {hash:08x}", bytes.len());
        if let Some((first_hash, first_bytes)) = &reference {
            assert_eq!(hash, *first_hash);
            assert!(bytes == *first_bytes);
        } else {
            reference = Some((hash, bytes));
        }
    }
}
