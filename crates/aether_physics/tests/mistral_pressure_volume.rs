use aether_geometry::{Face,Mesh};
use aether_math::Vec3;
use aether_physics::implicit::{pressure_volume,pressure_with_volume};

const REST:[[f64;3];4]=[
    [1.,1.,1.],[3.,1.,1.],[1.,3.,1.],[1.,1.,3.]
];

fn tetra()->Mesh{
    Mesh::new("Tetra",REST.to_vec(),vec![
        Face{vertices:vec![0,2,1],material_index:0,smooth:false},
        Face{vertices:vec![0,1,3],material_index:0,smooth:false},
        Face{vertices:vec![0,3,2],material_index:0,smooth:false},
        Face{vertices:vec![1,2,3],material_index:0,smooth:false},
    ])
}

fn triangle()->Mesh{
    Mesh::new("Triangle",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![
        Face{vertices:vec![0,1,2],material_index:0,smooth:false},
    ])
}

#[test]
fn pressure_volume_skips_zero_weight_triangles(){
    let m=tetra();
    assert!((pressure_volume(&m,None).unwrap()-4./3.).abs()<1e-12);
    let group=[0.,0.25,0.5,1.];
    assert!((pressure_volume(&m,Some(&group)).unwrap()-10./3.).abs()<1e-12);
}

#[test]
fn blender_target_volume_tetra_cases(){
    // Blender 5.2.2 d13f752e3b9c frames[1] reference positions.
    let cases:[(f64,Option<[f64;4]>,[[f64;3];4]);5]=[
        (0.,None,[
            [0.19999992847442627,0.19999992847442627,0.19018995761871338],
            [3.799999952316284,0.9999998807907104,0.9901899099349976],
            [0.9999998807907104,3.799999952316284,0.9901899099349976],
            [0.9999998807907104,0.9999998807907104,3.7901899814605713],
        ]),
        (0.,Some([0.,0.25,0.5,1.]),[
            [1.,1.,0.9901900291442871],
            [2.9749999046325684,0.9750000238418579,0.9651899933815002],
            [0.9500000476837158,2.950000047683716,0.9401900172233582],
            [0.9000000357627869,0.9000000357627869,2.8901901245117188],
        ]),
        (-0.1,Some([0.,0.25,0.5,1.]),[
            [1.,1.,0.9901900291442871],
            [2.9477498531341553,0.9477499723434448,0.9379399418830872],
            [0.8954999446868896,2.8954999446868896,0.885689914226532],
            [1.1179999113082886,1.1179999113082886,3.108189821243286],
        ]),
        (0.1,Some([0.,0.25,0.5,1.]),[
            [1.,1.,0.9901900291442871],
            [2.991349935531616,0.991349995136261,0.9815400242805481],
            [0.9827000498771667,2.9827001094818115,0.9728900194168091],
            [0.7692000269889832,0.7692000269889832,2.759390115737915],
        ]),
        (0.1,None,[
            [0.17470651865005493,0.17470651865005493,-0.3256036043167114],
            [3.82529354095459,0.9999999403953552,0.49968981742858887],
            [0.9999999403953552,3.82529354095459,0.49968981742858887],
            [0.9999999403953552,0.9999999403953552,3.3249833583831787],
        ]),
    ];
    let gravity=Vec3::new(0.,0.,-0.00981);
    let gravity_array=[0.,0.,-0.00981];
    for (density,weights,next) in cases{
        let m=tetra();
        let group=weights.as_ref().map(|w|w.as_slice());
        let force=pressure_with_volume(&m,0.,Some(2.),0.3,1.5,density,gravity,Vec3::ZERO,group).unwrap();
        for i in 0..4{
            for j in 0..3{
                let actual=REST[i][j]+force[i][j]+gravity_array[j];
                assert!((actual-next[i][j]).abs()<1e-6,"density {density}, vertex {i}, component {j}: {actual} != {}",next[i][j]);
            }
        }
    }
}

#[test]
fn pressure_volume_threshold_and_initial_volume_branches(){
    let m=tetra();
    let rest_volume=pressure_volume(&m,None).unwrap();
    let gravity=Vec3::new(0.,0.,-0.00981);
    let from_initial=pressure_with_volume(&m,rest_volume,None,0.3,1.5,0.,gravity,Vec3::ZERO,None).unwrap();
    let from_target=pressure_with_volume(&m,0.,Some(rest_volume),0.3,1.5,0.,gravity,Vec3::ZERO,None).unwrap();
    assert_eq!(from_initial,from_target);

    let triangle=triangle();
    // Vertical triangle: a nonzero gradient would produce measurable Y forces.
    // Real Blender 5.2.2 at density=1e-10 (below 1e-6 kg/m3 threshold) gave zero Y.
    let vertical=Mesh::new("Vertical",vec![[0.,0.,1.],[2.,0.,1.],[0.,0.,3.]],vec![
        Face{vertices:vec![0,1,2],material_index:0,smooth:false},
    ]);
    let force=pressure_with_volume(&vertical,0.,None,0.,1.,1e-10,gravity,Vec3::ZERO,None).unwrap();
    assert_eq!(force,vec![[0.;3];3]);
    assert!(pressure_with_volume(&triangle,0.,Some(2.),0.3,1.5,0.,Vec3::ZERO,Vec3::ZERO,None).is_err());
}
