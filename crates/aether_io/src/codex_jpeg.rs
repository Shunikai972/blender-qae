#![forbid(unsafe_code)]
//! Baseline sequential JPEG. RGB8 input/output, top row first.
//! One interleaved JFIF scan. Reject unsupported modes instead of partial images.

const ZZ: [usize; 64] = [
 0,1,8,16,9,2,3,10,17,24,32,25,18,11,4,5,
 12,19,26,33,40,48,41,34,27,20,13,6,7,14,21,28,
 35,42,49,56,57,50,43,36,29,22,15,23,30,37,44,51,
 58,59,52,45,38,31,39,46,53,60,61,54,47,55,62,63
];
type Result<T> = std::result::Result<T, &'static str>;
type Block = [f64;64];

fn basis() -> Block {
    std::array::from_fn(|i| {
        let (u,x)=(i/8,i%8);
        if u==0 { 0.125_f64.sqrt() }
        else { 0.5*((2*x+1) as f64*u as f64*std::f64::consts::PI/16.).cos() }
    })
}
fn transform(input:&Block, b:&Block, inverse:bool) -> Block {
    let mut a=*input;
    for _ in 0..2 {
        let mut next=[0.;64];
        for i in 0..8 {
            for j in 0..8 {
                for k in 0..8 {
                    next[j*8+i]+=a[i*8+k]*b[if inverse {k*8+j} else {j*8+k}];
                }
            }
        }
        a=next;
    }
    a
}

#[derive(Default)]
struct BitsOut { data:Vec<u8>, byte:u8, used:u8 }
impl BitsOut {
    fn put(&mut self, value:u16, count:u8) {
        for shift in (0..count).rev() {
            self.byte=self.byte<<1 | ((value>>shift)&1) as u8;
            self.used+=1;
            if self.used==8 {
                self.data.push(self.byte);
                if self.byte==255 { self.data.push(0); }
                self.used=0;
                self.byte=0;
            }
        }
    }
    fn amplitude(&mut self,v:i32,n:u8) {
        self.put(if v<0 {(v-1) as u16} else {v as u16},n)
    }
}
fn segment(out:&mut Vec<u8>,id:u8,bytes:&[u8]) {
    out.extend([255,id]);
    out.extend(((bytes.len()+2) as u16).to_be_bytes());
    out.extend(bytes);
}
fn category(value:i32)->u8 { (32-value.unsigned_abs().leading_zeros()) as u8 }

/// Encode RGB8 to 4:4:4 baseline JFIF. Quality ranges from 1 through 100.
pub fn encode(width:u16,height:u16,rgb:&[[u8;3]],quality:u8)->Result<Vec<u8>> {
    let (w,h)=(width as usize,height as usize);
    if w==0 || h==0 || w*h!=rgb.len() || !(1..=100).contains(&quality) {
        return Err("invalid JPEG dimensions or quality");
    }
    let mut out=vec![255,216];
    segment(&mut out,224,b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let scale=if quality<50 {5000/quality as usize} else {200-2*quality as usize};
    let q:[u8;64]=std::array::from_fn(|i|{
        let r=(i/8)*(i/8)+(i%8)*(i%8);
        ((scale*(10+r*2)+50)/100).clamp(1,255) as u8
    });
    let mut qt=vec![0];
    qt.extend(ZZ.map(|i|q[i]));
    segment(&mut out,219,&qt);
    let mut frame=vec![8];
    frame.extend(height.to_be_bytes());
    frame.extend(width.to_be_bytes());
    frame.extend([3,1,17,0,2,17,0,3,17,0]);
    segment(&mut out,192,&frame);
    // Canonical fixed length codes. Leave all-ones unassigned for fill bits.
    let mut dc=vec![0;17];
    dc[4]=12;
    dc.extend(0..12);
    segment(&mut out,196,&dc);
    let mut ac=vec![0;17];
    ac[0]=16;
    ac[8]=162;
    ac.extend([0,240]);
    for run in 0..16 { for n in 1..=10 {ac.push(run*16+n);} }
    segment(&mut out,196,&ac);
    segment(&mut out,218,&[3,1,0,2,0,3,0,0,63,0]);
    let b=basis();
    let mut bits=BitsOut::default();
    let mut last=[0;3];
    for y in (0..h).step_by(8) {
        for x in (0..w).step_by(8) {
            let mut blocks=[[0.;64];3];
            for i in 0..64 {
                let [r,g,blue]=rgb[(y+i/8).min(h-1)*w+(x+i%8).min(w-1)].map(f64::from);
                blocks[0][i]=0.299*r+0.587*g+0.114*blue-128.;
                blocks[1][i]=-0.168736*r-0.331264*g+0.5*blue;
                blocks[2][i]=0.5*r-0.418688*g-0.081312*blue;
            }
            for c in 0..3 {
                let d=transform(&blocks[c],&b,false);
                let coeff=ZZ.map(|k|(d[k]/q[k] as f64).round() as i32);
                let diff=coeff[0]-last[c];
                last[c]=coeff[0];
                let n=category(diff);
                if n>11 {return Err("DC overflow")}
                bits.put(n.into(),4);
                bits.amplitude(diff,n);
                let mut run=0;
                for &v in &coeff[1..] {
                    if v==0 {run+=1; continue}
                    while run>=16 {bits.put(1,8);run-=16;}
                    let n=category(v);
                    if n>10 {return Err("AC overflow")}
                    bits.put(1+run*10+n as u16,8);
                    bits.amplitude(v,n);
                    run=0;
                }
                if run>0 {bits.put(0,8);}
            }
        }
    }
    while bits.used!=0 {bits.put(1,1);}
    out.extend(bits.data);
    out.extend([255,217]);
    Ok(out)
}

fn take<'a>(s:&mut &'a [u8],n:usize)->Result<&'a [u8]> {
    let (a,b)=s.split_at_checked(n).ok_or("truncated JPEG")?;
    *s=b;
    Ok(a)
}
fn byte(s:&mut &[u8])->Result<u8> {Ok(take(s,1)?[0])}
fn word(s:&mut &[u8])->Result<usize>{
    let a=take(s,2)?;
    Ok(a[0] as usize*256+a[1] as usize)
}
fn marker(s:&mut &[u8])->Result<u8>{
    if byte(s)?!=255 {return Err("missing JPEG marker")}
    loop {let id=byte(s)?;if id!=255 {return Ok(id)}}
}
struct Reader<'a>{data:&'a [u8],left:u8,current:u8}
impl Reader<'_>{
    fn bit(&mut self)->Result<usize>{
        if self.left==0 {
            self.current=byte(&mut self.data)?;
            if self.current==255 && byte(&mut self.data)?!=0 {return Err("premature marker")}
            self.left=8;
        }
        self.left-=1;
        Ok(((self.current>>self.left)&1) as usize)
    }
    fn amplitude(&mut self,n:u8)->Result<i32>{
        if n==0 {return Ok(0)}
        let mut a=0;
        for _ in 0..n {a=2*a+self.bit()? as i32;}
        Ok(if a<1<<(n-1) {a+1-(1<<n)} else {a})
    }
}
#[derive(Default)]
struct Table { counts:[u8;16],symbols:Vec<u8> }
impl Table {
    fn read(&self,r:&mut Reader)->Result<u8>{
        let (mut offset,mut code)=(0,0);
        for &n in &self.counts {
            code=code*2+r.bit()?;
            if code<(n as usize) {return Ok(self.symbols[offset+code])}
            code-=n as usize;
            offset+=n as usize;
        }
        Err("invalid Huffman code")
    }
}
#[derive(Default)]
struct Component {
    id:u8,h:usize,v:usize,q:usize,dc:usize,ac:usize,last:i32,blocks:Vec<Block>
}
impl Component {
    fn decode(&mut self,r:&mut Reader,t:&[Table;8],q:&Block,b:&Block)->Result<()> {
        self.blocks.clear();
        for _ in 0..self.h*self.v {
            let mut coeff=[0.;64];
            let n=t[self.dc].read(r)?;
            if n>11 {return Err("invalid DC magnitude")}
            self.last+=r.amplitude(n)?;
            if self.last.abs()>2048 {return Err("DC out of range")}
            coeff[0]=self.last as f64*q[0];
            let mut k=1;
            while k<64 {
                let symbol=t[self.ac].read(r)?;
                if symbol==0 {break}
                if symbol==240 {k+=16;if k>64{return Err("bad zero run")}continue}
                k+=(symbol>>4) as usize;
                let n=symbol&15;
                if k>=64 || n==0 || n>10 {return Err("invalid AC")}
                coeff[ZZ[k]]=r.amplitude(n)? as f64*q[ZZ[k]];
                k+=1;
            }
            self.blocks.push(transform(&coeff,b,true));
        }
        Ok(())
    }
    fn sample(&self,x:usize,y:usize,mh:usize,mv:usize)->f64{
        let (x,y)=(x*self.h/mh,y*self.v/mv);
        self.blocks[y/8*self.h+x/8][y%8*8+x%8].round().clamp(-128.,127.)
    }
}

/// Decode grayscale or YCbCr baseline sequential JPEG, with nearest chroma expansion.
/// The caller provides a pixel budget before any image-sized allocation.
pub fn decode(mut s:&[u8],max_pixels:usize)->Result<(usize,usize,Vec<[u8;3]>)>{
    if marker(&mut s)?!=216 {return Err("missing SOI")}
    let (mut w,mut h)=(0,0);
    let mut comps=Vec::<Component>::new();
    let mut tables:[Table;8]=Default::default();
    let mut quant=[[0.;64];4];
    let mut interval=0;
    loop {
        let id=marker(&mut s)?;
        let len=word(&mut s)?.checked_sub(2).ok_or("short segment")?;
        let mut a=take(&mut s,len)?;
        match id {
            224..=239 | 254=>{
                if id==238 && a.starts_with(b"Adobe") && a.get(11)!=Some(&1) {
                    return Err("unsupported Adobe color transform")
                }
                continue
            }
            221=>interval=word(&mut a)?,
            219=>while !a.is_empty() {
                let idx=byte(&mut a)? as usize;
                if idx>=4 {return Err("unsupported quantizer")}
                for k in ZZ {
                    let v=byte(&mut a)?;
                    if v==0 {return Err("zero quantizer")}
                    quant[idx][k]=v as f64;
                }
            },
            196=>while !a.is_empty(){
                let spec=byte(&mut a)?;
                if spec&0xec!=0 {return Err("invalid table index")}
                let t=&mut tables[(spec>>4) as usize*4+(spec&3) as usize];
                t.counts.copy_from_slice(take(&mut a,16)?);
                let mut free=1_i32;
                let mut total=0;
                for n in t.counts {
                    free=free*2-n as i32;
                    if free<=0 {return Err("oversubscribed Huffman tree")}
                    total+=n as usize;
                }
                if total==0 || total>256 {return Err("invalid symbol count")}
                t.symbols=take(&mut a,total)?.to_vec();
            },
            192=>{
                if !comps.is_empty() || byte(&mut a)?!=8 {return Err("expected 8-bit baseline")}
                h=word(&mut a)?;
                w=word(&mut a)?;
                if w==0 || h==0 || w*h>max_pixels {return Err("pixel budget or dimensions")}
                let n=byte(&mut a)?;
                if !matches!(n,1|3){return Err("unsupported color space")}
                for i in 0..n {
                    let id=byte(&mut a)?;
                    if n==3 && id!=i+1 {return Err("expected YCbCr components")}
                    let hv=byte(&mut a)?;
                    let (x,y)=((hv>>4) as usize,(hv&15) as usize);
                    let q=byte(&mut a)? as usize;
                    if !(1..=4).contains(&x) || !(1..=4).contains(&y) || q>3 || (n==1 && hv!=17) {
                        return Err("unsupported sampling")
                    }
                    comps.push(Component{id,h:x,v:y,q,..Default::default()});
                }
                if comps.iter().map(|c|c.h*c.v).sum::<usize>()>10 {return Err("MCU too large")}
            }
            218=>{
                if comps.is_empty() || byte(&mut a)? as usize!=comps.len() {return Err("expected single scan")}
                for c in &mut comps {
                    if byte(&mut a)?!=c.id || quant[c.q][0]==0. {return Err("bad scan component")}
                    let spec=byte(&mut a)?;
                    if spec&0xcc!=0 {return Err("bad Huffman selector")}
                    c.dc=(spec>>4) as usize;
                    c.ac=4+(spec&3) as usize;
                }
                if a!=[0,63,0] {return Err("unsupported spectral selection")}
                break
            }
            _=>return Err("unsupported JPEG marker")
        }
        if !a.is_empty(){return Err("trailing segment data")}
    }
    let b=basis();
    let mut r=Reader{data:s,current:0,left:0};
    let mut out=Vec::new();
    out.try_reserve_exact(w*h).map_err(|_|"allocation failed")?;
    out.resize(w*h,[0;3]);
    let mh=comps.iter().map(|c|c.h).max().ok_or("no frame")?;
    let mv=comps.iter().map(|c|c.v).max().ok_or("no frame")?;
    let mut mcu=0;
    for y in (0..h).step_by(mv*8){
        for x in (0..w).step_by(mh*8){
            if interval!=0 && mcu!=0 && mcu%interval==0 {
                r.left=0;
                if marker(&mut r.data)?!=208+((mcu/interval-1)%8) as u8 {return Err("restart sequence")}
                for c in &mut comps {c.last=0;}
            }
            mcu+=1;
            for c in &mut comps {c.decode(&mut r,&tables,&quant[c.q],&b)?;}
            for dy in 0..(h-y).min(mv*8){
                for dx in 0..(w-x).min(mh*8){
                    let sample=|i:usize|comps[i].sample(dx,dy,mh,mv);
                    let l=sample(0)+128.;
                    let (u,v)=if comps.len()==3 {(sample(1),sample(2))}else{(0.,0.)};
                    out[(y+dy)*w+x+dx]=[l+1.402*v,l-0.344136*u-0.714136*v,l+1.772*u].map(|f|f.round() as u8);
                }
            }
        }
    }
    if marker(&mut r.data)?!=217 {return Err("missing EOI")}
    Ok((w,h,out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn odd_dimensions_and_truncation(){
        let src:Vec<_>=(0..187).map(|i|[(i*3) as u8,(i*7) as u8,(i*11) as u8]).collect();
        let data=encode(17,11,&src,100).unwrap();
        let (w,h,p)=decode(&data,187).unwrap();
        assert_eq!((w,h),(17,11));
        assert!(p.iter().flatten().zip(src.iter().flatten()).all(|(a,b)|a.abs_diff(*b)<=4));
        assert!(decode(&data,186).is_err());
        for i in 0..data.len(){assert!(decode(&data[..i],187).is_err());}
        assert!(encode(1,1,&[],0).is_err());
    }
}

