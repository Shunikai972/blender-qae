#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use std::collections::BTreeMap;
type M=[f64;16];
const I:M=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
fn eval(n:&str,p:impl IntoIterator<Item=(&'static str,V)>)->V{
    eval_blender_node(n,&p.into_iter().map(|(k,v)|(k.to_owned(),v)).collect::<BTreeMap<_,_>>()).unwrap()
}
fn eval_output(n:&str,m:M,o:&str)->V{
    eval(n,[("Matrix",V::Matrix4(m)),("Output",V::Text(o.into()))])
}
fn close(a:f64,b:f64,e:f64){assert!((a-b).abs()<=e,"{a} != {b}");}
#[test]
fn full_matrix_inverse_and_singular_flag(){
    let m=[1.5,0.25,-0.5,2.,-0.75,2.,0.25,-3.,0.5,0.75,1.25,4.,0.125,-0.25,0.375,2.];
    let V::Matrix4(inv)=eval_output("FunctionNodeInvertMatrix",m,"Matrix")else{panic!("inverse missing")};
    let V::Matrix4(back)=eval("FunctionNodeMatrixMultiply",[("Matrix",V::Matrix4(m)),("Matrix_001",V::Matrix4(inv))])else{panic!()};
    for (a,b)in back.into_iter().zip(I){close(a,b,1e-6)}
    assert!(matches!(eval_output("FunctionNodeInvertMatrix",[0.;16],"Invertible"),V::Bool(false)));
    assert!(matches!(eval_output("FunctionNodeInvertMatrix",[0.;16],"Matrix"),V::Matrix4(x) if x==I));
    assert!(matches!(eval("FunctionNodeMatrixDeterminant",[("Matrix",V::Matrix4(m))]),V::Float(x) if x!=0.));
}
#[test]
fn actual_homogeneous_division_is_not_affine(){
    let mut m=I;m[15]=-2.;m[3]=3.;m[7]=-1.;
    let p=[("Transform",V::Matrix4(m)),("Vector",V::Vec3([1.,2.,3.]))];
    assert!(matches!(eval("FunctionNodeProjectPoint",p.clone()),V::Vec3(v) if v==[2.,0.5,1.5]));
    assert!(matches!(eval("FunctionNodeTransformPoint",p.clone()),V::Vec3(v) if v==[4.,1.,3.]));
    assert!(matches!(eval("FunctionNodeTransformDirection",p),V::Vec3(v) if v==[1.,2.,3.]));
    m[15]=0.;
    assert!(matches!(eval("FunctionNodeProjectPoint",[("Transform",V::Matrix4(m))]),V::InvalidInput(_)));
}
#[test]
fn svd_reconstructs_full_rank_and_rank_deficient_blocks(){
    for m in [
        [1.5,0.25,-0.5,0.,-0.75,2.,0.25,0.,0.5,0.75,1.25,0.,0.,0.,0.,1.],
        [1.,2.,3.,0.,0.,0.,0.,0.,0.25,-1.,2.,0.,0.,0.,0.,1.],
        [0.;16],I
    ]{
        let V::Matrix4(u)=eval_output("FunctionNodeMatrixSVD",m,"U")else{panic!("U missing")};
        let V::Vec3(s)=eval_output("FunctionNodeMatrixSVD",m,"S")else{panic!("S missing")};
        let V::Matrix4(v)=eval_output("FunctionNodeMatrixSVD",m,"V")else{panic!("V missing")};
        assert!(s[0]>=s[1]&&s[1]>=s[2]&&s[2]>=0.);
        for r in 0..3{for c in 0..3{
            let recon=(0..3).map(|k|u[4*r+k]*s[k]*v[4*c+k]).sum::<f64>();close(recon,m[4*r+c],2e-6);
            for w in [u,v]{let ortho=(0..3).map(|k|w[4*k+r]*w[4*k+c]).sum::<f64>();close(ortho,if r==c{1.}else{0.},2e-6);}
        }}
    }
}
#[test]
fn rotation_pivots_and_zero_quaternion_are_typed(){
    assert!(matches!(eval("FunctionNodeQuaternionToRotation",[("W",V::Float(0.))]),V::Quat(x) if x==[1.,0.,0.,0.]));
    let p=[("Rotation",V::Quat([1.,0.,0.,0.])),("Axis",V::Text("Z".into())),("Pivot Axis",V::Text("Z".into())),("Vector",V::Vec3([3.,2.,1.]))];
    assert!(matches!(eval("FunctionNodeAlignRotationToVector",p),V::Quat(x) if x==[1.,0.,0.,0.]));
    assert!(matches!(eval("FunctionNodeRotationToAxisAngle",[("Rotation",V::Quat([1.,0.,0.,0.])),("Output",V::Text("Axis".into()))]),V::Vec3(x) if x==[0.,1.,0.]));
}
#[test]
fn color_and_constants_preserve_domains(){
    let V::Color(c)=eval("FunctionNodeCombineColor",[("Mode",V::Text("HSV".into())),("Red",V::Float(1.25)),("Green",V::Float(0.65)),("Blue",V::Float(2.5))])else{panic!()};
    close(c[0]as f64,2.5,1e-6);close(c[1]as f64,0.875,1e-6);
    assert!(matches!(eval("FunctionNodeInputInt",[("Value",V::Int(16777221))]),V::Int(16777221)));
    assert!(matches!(eval("FunctionNodeInputInt",[("Value",V::Int(i64::MAX))]),V::InvalidInput(_)));
    assert!(matches!(eval("FunctionNodeInputVector",[("Dimensions",V::Int(5))]),V::InvalidInput(_)));
    assert!(matches!(eval("FunctionNodeInputString",[("Value",V::Text("café".into()))]),V::Text(x) if x=="café"));
}
#[test]
fn wrong_socket_and_nonfinite_data_do_not_turn_into_defaults(){
    assert!(matches!(eval("FunctionNodeMatrixDeterminant",[("Matrix",V::Text("bad".into()))]),V::InvalidInput(_)));
    assert!(matches!(eval("FunctionNodeSeparateMatrix",[("Output",V::Text("nonsense".into()))]),V::InvalidInput(_)));
    assert!(matches!(eval("FunctionNodeRotateVector",[("Vector",V::Vec3([f64::NAN,0.,0.]))]),V::InvalidInput(_)));
    assert!(matches!(eval("FunctionNodeAxesToRotation",[("Primary Axis Mode",V::Text("Q".into()))]),V::InvalidInput(_)));
}

