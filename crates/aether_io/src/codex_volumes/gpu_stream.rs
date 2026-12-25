//! Read-only bounded sparse volume streaming for renderer integration.
//! CPU storage only. No GPU types, allocation of bounding boxes or implicit resampling.
use super::{SparseGrid,bit};
use aether_core::AetherError;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("sparse volume stream: {s}"))}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct SparseStreamBudget{pub max_tiles:usize,pub max_leaf_blocks:usize,pub max_source_bytes:usize}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct SparseStreamStats {
    pub tiles:usize,pub leaf_blocks:usize,
    /// Number of active tile region records, not expanded voxels.
    pub active_tiles:usize,
    pub active_leaf_voxels:u64,
    pub active_voxels_in_tiles:u64,
    /// Logical serialized CPU source bytes (metadata excluded); GPU layout/alignment not included.
    pub source_bytes:usize,
    /// Inclusive index-space active bounds. i64 avoids overflow at signed coordinate extrema.
    pub active_bounds:Option<([i64;3],[i64;3])>,
}
#[derive(Clone,Copy,Debug)]
pub struct SparseTileRef<'a,const N:usize,T>{
    pub origin:[i32;3],pub side:i32,pub active:bool,pub value:&'a [T;N],
}
#[derive(Clone,Copy,Debug)]
pub struct SparseLeafRef<'a,const N:usize,T>{
    pub origin:[i32;3],
    /// 64 bytes; bit i (least-significant bit first), i=x*64+y*8+z.
    pub active_mask:&'a [u8;64],
    /// All 512 values, including inactive non-background values; same index as mask.
    pub values:&'a [[T;N]],
}
/// Borrowed view; caller owns upload and any GPU copies. Matrix row-vector convention.
/// Nonlinear transforms deliberately rejected for this affine GPU entry point.
pub struct SparseAffineStream<'a,const N:usize,T:Copy>{
    grid:&'a SparseGrid<N,T>,
    world_to_index:[[f64;4];4],
    stats:SparseStreamStats,
}
impl<'a,const N:usize,T:Copy> SparseAffineStream<'a,N,T>{
    pub fn background(&self)->&'a [T;N]{&self.grid.background}
    pub fn index_to_world(&self)->&'a [[f64;4];4]{&self.grid.index_to_world}
    pub fn world_to_index(&self)->&[[f64;4];4]{&self.world_to_index}
    pub fn stats(&self)->SparseStreamStats{self.stats}
    /// Independent tiles, including inactive tiles with stored values. No expansion.
    pub fn tiles(&self)->impl Iterator<Item=SparseTileRef<'a,N,T>>+'_{
        let grid=self.grid;grid.tiles.iter().map(|(&(side,origin),(value,active))|SparseTileRef{origin,side,active:*active,value})
    }
    /// Borrow full fixed-size leaf blocks and mask. All payloads remain on CPU.
    pub fn leaf_blocks(&self)->impl Iterator<Item=SparseLeafRef<'a,N,T>>+'_{
        let grid=self.grid;grid.leaves.iter().map(|(&origin,(active_mask,values))|SparseLeafRef{origin,active_mask,values})
    }
    pub fn sample(&self,index:[i32;3])->([T;N],bool){self.grid.sample(index)}
    pub fn active_regions(&self)->impl Iterator<Item=([i32;3],i32,[T;N])>+'_ {self.grid.active_regions()}
}
fn inverse(m:&[[f64;4];4])->Option<[[f64;4];4]>{
    if !m.iter().flatten().all(|v|v.is_finite())||[m[0][3],m[1][3],m[2][3],m[3][3]]!=[0.,0.,0.,1.]{return None}
    let [a,b,c]=[m[0],m[1],m[2]].map(|r|[r[0],r[1],r[2]]);
    let cross=|a:[f64;3],b:[f64;3]|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
    let cols=[cross(b,c),cross(c,a),cross(a,b)];let d=a.into_iter().zip(cols[0]).map(|(x,y)|x*y).sum::<f64>();if !d.is_finite()||d==0.{return None}
    let mut inv=[[0.;4];4];for i in 0..3{for j in 0..3{inv[i][j]=cols[j][i]/d}}
    for j in 0..3{inv[3][j]=-(0..3).map(|i|m[3][i]*inv[i][j]).sum::<f64>();}inv[3][3]=1.;
    inv.iter().flatten().all(|v|v.is_finite()).then_some(inv)
}
impl<const N:usize,T:Copy> SparseGrid<N,T>{
    /// Validate record budgets before the caller allocates GPU pages. Linear
    /// overhead covers exact CPU values, coordinates, masks, affine matrices,
    /// not storage alignment or device heap consumption.
    pub fn affine_stream_view(&self,budget:SparseStreamBudget)->Result<SparseAffineStream<'_,N,T>,AetherError>{
        if self.frustum.is_some(){return Err(bad("non-affine frustum requires explicit renderer support"))}
        let world_to_index=inverse(&self.index_to_world).ok_or_else(||bad("invalid affine transform"))?;
        let tiles=self.tiles.len();let leaves=self.leaves.len();
        if tiles>budget.max_tiles||leaves>budget.max_leaf_blocks{return Err(bad("record budget exceeded"))}
        let width=std::mem::size_of::<[T;N]>();
        if width==0{return Err(bad("zero-size value type"))}
        let source=width.checked_add(17).and_then(|w|w.checked_mul(tiles)).and_then(|n|n.checked_add(leaves.checked_mul(width.checked_mul(512)?.checked_add(76)?)?)).and_then(|n|n.checked_add(width.checked_add(256)?)).ok_or_else(||bad("source byte overflow"))?;
        if source>budget.max_source_bytes{return Err(bad("source byte budget exceeded"))}
        let mut stats=SparseStreamStats{tiles,leaf_blocks:leaves,active_tiles:0,active_leaf_voxels:0,active_voxels_in_tiles:0,source_bytes:source,active_bounds:None};
        let grow=|stats:&mut SparseStreamStats,p:[i32;3],side:i32|{
            let lo=p.map(i64::from);let hi=lo.map(|x|x+i64::from(side)-1);
            stats.active_bounds=Some(match stats.active_bounds{None=>(lo,hi),Some((a,b))=>(std::array::from_fn(|i|a[i].min(lo[i])),std::array::from_fn(|i|b[i].max(hi[i])))});
        };
        for (&(s,p),(_,on)) in &self.tiles{
            if !matches!(s,8|128|4096)||p.iter().any(|&v|v%s!=0){return Err(bad("tile alignment"))}
            if *on{stats.active_tiles+=1;stats.active_voxels_in_tiles=stats.active_voxels_in_tiles.checked_add((s as u64).pow(3)).ok_or_else(||bad("tile count overflow"))?;grow(&mut stats,p,s);}
        }
        for (&p,(mask,values)) in &self.leaves{
            if values.len()!=512||p.iter().any(|&v|v%8!=0){return Err(bad("leaf layout"))}
            for i in 0..512{if bit(mask,i){stats.active_leaf_voxels+=1;grow(&mut stats,[p[0]+((i>>6)&7) as i32,p[1]+((i>>3)&7) as i32,p[2]+(i&7) as i32],1);}}
        }
        Ok(SparseAffineStream{grid:self,world_to_index,stats})
    }
}
