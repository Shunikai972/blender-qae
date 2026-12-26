#![forbid(unsafe_code)]
//! Budgeted sampling of a bounded OpenVDB index window, without a crate dependency.
use super::{Grid,Index};
use std::collections::BTreeSet;

pub struct Window<const N:usize> {
    /// Includes the one-voxel halo and inactive values different from background.
    pub samples:Grid<N>,
    /// Original active voxels inside the requested inclusive interval only.
    pub active:BTreeSet<Index>,
}

impl<const N:usize> Window<N> {
    /// Pass the row-vector index_to_world matrix of an affine SparseGrid.
    /// The caller must reject frustum maps before calling this constructor.
    pub fn read<T:Copy+Into<f64>>(
        matrix:[[f64;4];4], background:[T;N], min:Index, max:Index,
        budget:usize, mut sample:impl FnMut(Index)->([T;N],bool)
    )->Result<Self,&'static str>{
        let scale=matrix[0][0];
        let origin=[matrix[3][0],matrix[3][1],matrix[3][2]];
        let expected=[
            [scale,0.,0.,0.],[0.,scale,0.,0.],[0.,0.,scale,0.],
            [origin[0],origin[1],origin[2],1.],
        ];
        if matrix!=expected {return Err("only uniform axis-aligned affine grids are supported")}
        let mut samples=Grid::new(origin,scale,background.map(Into::into))?;
        let mut cells=1usize;
        for i in 0..3 {
            if min[i]>max[i] || min[i]==i32::MIN || max[i]==i32::MAX {
                return Err("invalid window or halo overflow");
            }
            let len=usize::try_from(i64::from(max[i])-i64::from(min[i])+3)
                .map_err(|_|"window overflow")?;
            cells=cells.checked_mul(len).ok_or("volume overflow")?;
        }
        if cells>budget {return Err("sample budget exceeded")}
        let mut active=BTreeSet::new();
        for x in min[0]-1..=max[0]+1 {
            for y in min[1]-1..=max[1]+1 {
                for z in min[2]-1..=max[2]+1 {
                    let p=[x,y,z];
                    let (v,on)=sample(p);
                    let value:[f64;N]=v.map(Into::into);
                    if !value.iter().all(|n|n.is_finite()) {return Err("nonfinite sample")}
                    if on || value!=samples.background {samples.values.insert(p,value);}
                    if on && (0..3).all(|i| (min[i]..=max[i]).contains(&p[i])) {active.insert(p);}
                }
            }
        }
        Ok(Self{samples,active})
    }
    /// Drop the halo after one stencil operation, keeping authored topology.
    pub fn interior<const M:usize>(&self,mut output:Grid<M>)->Result<Grid<M>,&'static str>{
        if self.samples.origin!=output.origin || self.samples.voxel_size!=output.voxel_size {
            return Err("changed grid transform");
        }
        output.values.retain(|p,_|self.active.contains(p));
        if output.values.len()!=self.active.len(){return Err("incomplete stencil output")}
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MATRIX:[[f64;4];4]=[
        [0.5,0.,0.,0.],[0.,0.5,0.,0.],[0.,0.,0.5,0.],[2.,3.,4.,1.]
    ];
    #[test]
    fn signed_background_and_halo(){
        let mut count=0;
        let window=Window::read(MATRIX,[3f32],[-1,0,0],[-1,0,0],27,|p|{
            count+=1;
            ([(p[0]+1) as f32*0.5],p[0]==-1)
        }).unwrap();
        assert_eq!(count,27);
        let grad=window.interior(window.samples.gradient()).unwrap();
        assert_eq!(grad.values.len(),1);
        assert_eq!(grad.get([-1,0,0]),[1.,0.,0.]);
        assert_eq!(grad.world([-1,0,0]),[1.5,3.,4.]);
    }
    #[test]
    fn bounds_checked_before_sampling(){
        for (lo,hi) in [(0,0),(1,0),(i32::MIN,0),(-10000000,10000000)]{
            assert!(Window::read(MATRIX,[0f64;3],[lo;3],[hi;3],26,|_|panic!()).is_err());
        }
        let mut bad=MATRIX;
        bad[1][1]=2.;
        assert!(Window::read(bad,[0f32],[0;3],[0;3],27,|_|panic!()).is_err());
    }
}
