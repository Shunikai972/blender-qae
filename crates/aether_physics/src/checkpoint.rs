//! Typed, versioned native simulation checkpoints. No claim of Blender's BPHYS format.
//! A record uses bit-exact round-trip binary64 JSON parsing, length and CRC32 integrity.
//! Writes use new filenames only, existing frames are never overwritten.
use super::{ClothSimulation,RigidBodyWorld,ParticleSystem};
use aether_core::AetherError;
use serde::{Deserialize,Serialize};
use std::io::{Read,Write};
use std::path::{Path,PathBuf};
use std::fs::{File,OpenOptions};
const MAGIC:&[u8;8]=b"AETSIM02";
const MAX:usize=64*1024*1024;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("simulation checkpoint: {s}"))}
fn io(e:std::io::Error)->AetherError{AetherError::IoError(e.to_string())}
fn crc32(data:&[u8])->u32{let mut crc=0xffff_ffffu32;for &b in data{crc^=b as u32;for _ in 0..8{crc=(crc>>1)^((0u32.wrapping_sub(crc&1))&0xedb8_8320)}}!crc}
fn finite(p:[f64;3])->bool{p.iter().all(|v|v.is_finite())}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(tag="kind",content="state")]
pub enum SimulationState{Cloth(ClothSimulation),Rigid(RigidBodyWorld),Particles(ParticleSystem)}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct FrameCheckpoint{pub frame:u32,pub time:f64,pub state:SimulationState}
impl FrameCheckpoint{
    fn validate(&self)->Result<(),AetherError>{
        if !self.time.is_finite()||self.time<0.{return Err(bad("time"))}
        let ok=match &self.state{
            SimulationState::Particles(p)=>finite(p.emitter_origin)&&finite(p.gravity)&&p.ground_z.is_finite()&&p.drag.is_finite()&&p.drag>=0.&&p.particles.len()<=1_000_000&&p.particles.iter().all(|p|finite(p.position)&&finite(p.velocity)&&p.age.is_finite()&&p.lifetime.is_finite()&&p.age>=0.&&p.lifetime>0.&&p.age<p.lifetime),
            SimulationState::Rigid(w)=>w.frame==self.frame&&finite(w.gravity)&&w.ground_z.is_finite()&&w.bodies.len()<=65536&&w.bodies.iter().all(|b|finite(b.position)&&finite(b.velocity)&&b.mass.is_finite()&&b.mass>=0.&&b.radius.is_finite()&&b.radius>0.&&(0.0..=1.).contains(&b.restitution)&&b.friction.is_finite()&&b.friction>=0.),
            SimulationState::Cloth(c)=>{let n=c.mesh.vertices.len();c.frame==self.frame&&n<=1_000_000&&c.prev_positions.len()==n&&c.mesh.vertices.iter().chain(&c.prev_positions).copied().all(finite)&&finite(c.gravity)&&(0.0..=1.).contains(&c.damping)&&c.ground_z.is_none_or(|z|z.is_finite())&&c.pinned.iter().all(|&i|i<n)&&c.constraints.iter().all(|q|q.a<n&&q.b<n&&q.a!=q.b&&q.rest_length.is_finite()&&q.rest_length>=0.&&q.compliance.is_finite()&&q.compliance>=0.)&&c.mesh.edges.iter().all(|&[a,b]|(a as usize)<n&&(b as usize)<n)&&c.mesh.faces.iter().all(|f|f.vertices.iter().all(|&i|(i as usize)<n))}
        };
        if !ok{return Err(bad("invalid state or frame"))}Ok(())
    }
    pub fn to_bytes(&self)->Result<Vec<u8>,AetherError>{
        self.validate()?;
        let p=serde_json::to_vec(self).map_err(|e|bad(&e.to_string()))?;
        if p.len()>MAX{return Err(bad("payload limit"))}
        let mut b=Vec::with_capacity(20+p.len());b.extend(MAGIC);b.extend((p.len() as u64).to_le_bytes());b.extend(crc32(&p).to_le_bytes());b.extend(p);Ok(b)
    }
    pub fn from_bytes(b:&[u8])->Result<Self,AetherError>{
        if b.len()<20||b.len()>MAX+20||b.get(..8)!=Some(MAGIC){return Err(bad("magic, version or size"))}
        let n=u64::from_le_bytes(b[8..16].try_into().unwrap());if n!=(b.len()-20) as u64{return Err(bad("length"))}
        if u32::from_le_bytes(b[16..20].try_into().unwrap())!=crc32(&b[20..]){return Err(bad("CRC32 mismatch"))}
        let f:Self=serde_json::from_slice(&b[20..]).map_err(|e|bad(&e.to_string()))?;f.validate()?;Ok(f)
    }
    pub fn read(path:&Path)->Result<Self,AetherError>{
        let file=File::open(path).map_err(io)?;let mut b=Vec::new();file.take((MAX+21) as u64).read_to_end(&mut b).map_err(io)?;Self::from_bytes(&b)
    }
    /// Explicit non-destructive write; partial writes cannot decode as a valid record.
    /// No implicit directory creation, process execution, or path derivation from file contents.
    pub fn write_new(&self,path:&Path)->Result<(),AetherError>{
        let b=self.to_bytes()?;let mut file=OpenOptions::new().write(true).create_new(true).open(path).map_err(io)?;file.write_all(&b).map_err(io)?;file.sync_all().map_err(io)
    }
}
pub struct FrameCache{directory:PathBuf}
impl FrameCache{
    pub fn new(directory:&Path)->Result<Self,AetherError>{
        if !directory.is_dir(){return Err(bad("cache directory must exist"))}Ok(Self{directory:directory.to_owned()})
    }
    fn path(&self,frame:u32)->PathBuf{self.directory.join(format!("frame-{frame:010}.aetsim"))}
    pub fn record(&self,state:&FrameCheckpoint)->Result<(),AetherError>{state.write_new(&self.path(state.frame))}
    pub fn read(&self,frame:u32)->Result<FrameCheckpoint,AetherError>{let f=FrameCheckpoint::read(&self.path(frame))?;if f.frame!=frame{return Err(bad("frame index mismatch"))}Ok(f)}
}
