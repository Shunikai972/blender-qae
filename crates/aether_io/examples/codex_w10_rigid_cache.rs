#![forbid(unsafe_code)]
use aether_io::vdb_dense::bphys_cache::{read_bphys, write_raw_bphys, BphysKind, BphysChannel, BphysValues};
use std::{path::PathBuf, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args_os().nth(1).ok_or("missing directory")?);
    fs::create_dir(dir.join("native"))?;
    for f in 1..=6 {
        let name = format!("ProofRigid_{f:06}_00.bphys");
        let bytes = fs::read(dir.join("blendcache_rigid").join(&name))?;
        let mut frame = read_bphys(&bytes, Default::default())?;
        assert_eq!(frame.kind, BphysKind::RigidBody);
        assert_eq!(frame.count, 1);
        assert_eq!(frame.channels.len(), 2);
        assert!(matches!(frame.channels[&BphysChannel::Rotation], BphysValues::Quat4(_)));
        let raw = write_raw_bphys(&frame, Default::default())?;
        fs::write(dir.join("native").join(&name), raw)?;
        if f == 3 {
            let Some(BphysValues::Vec3(pos)) = frame.channels.get_mut(&BphysChannel::Location) else {
                return Err("missing position".into());
            };
            pos[0][2] += 0.125;
            fs::write(dir.join("negative.bphys"), write_raw_bphys(&frame, Default::default())?)?;
        }
    }
    Ok(())
}
