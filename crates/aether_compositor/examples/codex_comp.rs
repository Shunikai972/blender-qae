#![forbid(unsafe_code)]
use aether_compositor::{ImageBuffer,codex_context::*,blender_ops_w269::ExtensionMode::Clip,blender_ops_w271_c::InterpMode::*,blender_ops_w271_d::*};
fn print_buf(buf: &ImageBuffer) {
    print!("[");
    for (i, p) in buf.pixels.iter().enumerate() {
        if i > 0 {
            print!(",");
        }
        print!("[{},{},{},{}]", p[0], p[1], p[2], p[3]);
    }
    print!("]");
}

fn make_input_img(w: u32, h: u32) -> ImageBuffer {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let mut r = 0.08 + 0.72 * fx;
            let mut g = 0.12 + 0.65 * fy;
            let mut b = 0.18 + 0.55 * (1.0 - fx * fy);
            let a = 0.75 + 0.25 * ((x + y) % 3) as f32 / 2.0;
            // Bright HDR peaks for glare extraction
            if (x == 5 && y == 6) || (x == 11 && y == 10) {
                r = 3.2;
                g = 2.1;
                b = 0.9;
            } else if x == 8 && y == 4 {
                r = 0.7;
                g = 2.8;
                b = 4.5;
            }
            pixels.push([r, g, b, a]);
        }
    }
    ImageBuffer { width: w, height: h, pixels }
}

fn make_disp_field(w: u32, h: u32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = ((x as f32 * 0.4 + y as f32 * 0.2).sin()) * 2.5;
            let dy = ((y as f32 * 0.35 - x as f32 * 0.15).cos()) * 2.0;
            out.push([dx, dy]);
        }
    }

    out
}
fn main()->Result<(),String>{
    let img=make_input_img(16,16);
    let disp=make_disp_field(16,16);
    let mut cases=Vec::new();
    let info=image_info(&ImageBuffer::solid(16,8,[0.5;4]),[[1.,0.,0.],[0.,1.,0.]],[16,8])?;
    for (name,[w,h]) in [("Resolution",info.resolution),("Dimensions",info.dimensions)]{
        cases.push((name.into(),ImageBuffer::solid(16,16,[w as f32,h as f32,0.,1.])));
    }
    let mut velocity=ImageBuffer::solid(16,16,[4.,1.,0.5,-1.]);
    for (i,p) in velocity.pixels.iter_mut().enumerate(){if i%16>=8{p[0]=-2.;}}
    cases.push(("vector".into(),vector_blur(&img,&ImageBuffer::solid(16,16,[2.;4]),&velocity,8,1.)?));
    let t=SceneTime{frame:9,fps:24,fps_base:1.0};
    cases.push(("time".to_string(),ImageBuffer::solid(16,16,[9.0,t.seconds()?,t.factor(2,22,None),1.0])));
    for (name,mode) in [("Uniform",Coordinates::Uniform),("Normalized",Coordinates::Normalized),("Pixel",Coordinates::Pixel)]{
        cases.push((name.into(),image_coordinates(&img,[16,16],[0,0],mode)?));
    }
    let k=keying(&img,&ImageBuffer::solid(16,16,[0.1,0.9,0.1,1.0]),None,None,&KeySettings::default())?;
    cases.push(("keyImage".into(),k.image));
    cases.push(("keyMatte".into(),k.matte));
    cases.push(("keyEdges".into(),k.edges));
    cases.push(("id0".into(),id_mask(&img,1,false)?));
    cases.push(("id1".into(),id_mask(&img,1,true)?));
    for mode in [Bicubic,Anisotropic]{
        cases.push((format!("disp{mode:?}"),blender_displace(&img,&disp,mode,Clip,Clip)?));
        cases.push((format!("cp{mode:?}"),blender_corner_pin(&img,[0.12,0.08],[0.92,0.16],[0.82,0.90],[0.06,0.84],mode,Clip,Clip)?.0));
    }
    for jitter in [35,100]{
        cases.push((format!("sun{jitter}"),blender_glare(&img,&GlareParams{glare_type:GlareType::SunBeams,quality:GlareQuality::High,threshold:0.5,size:0.6,sun_position:[0.35,0.65],jitter:jitter as f32/100.0,..Default::default()})?.image));
    }
    print!("{{");
    for (i,(name,buf)) in cases.iter().enumerate(){
        if i!=0{print!(",")}
        print!("{name:?}:");
        print_buf(buf);
    }
    println!("}}");
    Ok(())
}
