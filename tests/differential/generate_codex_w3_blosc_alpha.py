"""Generate C-Blosc2 alpha-format v3 chunks from a local DLL built from official tag v2.0.0a5.

Configure with CMake in a separate target, no install; on newer compilers choose external
zstd (alpha's dictionary calls are not guarded when ZSTD is disabled) and forced
-include assert.h. The tested codec LZ4 uses alpha's bundled implementation.
"""
import ctypes as C,sys,os,struct,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
class Params(C.Structure):
    _fields_=[("compcode",C.c_int),("clevel",C.c_int),("use_dict",C.c_int),("typesize",C.c_size_t),("nthreads",C.c_uint32),("blocksize",C.c_size_t),("schunk",C.c_void_p),("filters",C.c_uint8*5),("filters_meta",C.c_uint8*5)]
def main(path):
    q=Path(path).resolve()
    dep=os.getenv("AETHER_REFERENCE_DLL_DEPENDENCIES")
    if dep:
        with os.add_dll_directory(dep):dll=C.CDLL(str(q))
    else:dll=C.CDLL(str(q))
    dll.blosc_init();dll.blosc_get_version_string.restype=C.c_char_p
    assert dll.blosc_get_version_string().startswith(b"2.0.0a5")
    dll.blosc2_create_cctx.argtypes=[Params];dll.blosc2_create_cctx.restype=C.c_void_p
    dll.blosc2_compress_ctx.argtypes=[C.c_void_p,C.c_size_t,C.c_void_p,C.c_void_p,C.c_size_t];dll.blosc2_compress_ctx.restype=C.c_int
    dll.blosc2_free_ctx.argtypes=[C.c_void_p]
    dll.blosc_set_compressor.argtypes=[C.c_char_p];dll.blosc_set_compressor.restype=C.c_int;assert dll.blosc_set_compressor(b"lz4")>=0
    dll.blosc_set_nthreads(1);dll.blosc_set_blocksize(C.c_size_t(4096))
    dll.blosc_compress.argtypes=[C.c_int,C.c_int,C.c_size_t,C.c_size_t,C.c_void_p,C.c_void_p,C.c_size_t];dll.blosc_compress.restype=C.c_int
    dll.blosc_decompress.argtypes=[C.c_void_p,C.c_void_p,C.c_size_t];dll.blosc_decompress.restype=C.c_int
    d=ROOT/"tests/fixtures_codex_w2_volumes/blosc2";d.mkdir(parents=True,exist_ok=True)
    records=[]
    for mode in ["nolock","ctx","plain"]:
        if mode=="nolock":os.environ["BLOSC_NOLOCK"]="1"
        else:os.environ.pop("BLOSC_NOLOCK",None)
        for f in [0,1,2]:
            for pattern in ["regular","planes"]:
                n=65536+148
                raw=bytes((i//4)%131 for i in range(n)) if pattern=="regular" else b"".join(struct.pack("<I",0x7f000000|(i%131)) for i in range(n//4))
                dst=C.create_string_buffer(n+32);src=C.create_string_buffer(raw)
                if mode=="ctx":
                    cp=Params(1,5,0,4,1,4096,None,(C.c_uint8*5)(0,0,0,0,f),(C.c_uint8*5)(0,0,0,0,0))
                    ctx=dll.blosc2_create_cctx(cp);assert ctx
                    size=dll.blosc2_compress_ctx(ctx,n,src,dst,len(dst));dll.blosc2_free_ctx(ctx)
                else:size=dll.blosc_compress(5,f,4,n,src,dst,len(dst))
                assert size>0 and size<=len(dst)
                b=dst.raw[:size];ref=C.create_string_buffer(n);assert dll.blosc_decompress(dst,ref,len(ref))==n and ref.raw==raw
                assert b[0]==3
                name=f"v3_lz4_f{f}_{'' if mode=='nolock' else mode+'_'}{pattern}.bin";p=d/name
                assert not p.exists(),p;p.write_bytes(b)
                records.append(dict(name=name,sha256=hashlib.sha256(b).hexdigest(),raw_sha256=hashlib.sha256(raw).hexdigest(),version=b[0],bytes=size,n=n,header=b[:32].hex()))
    dll.blosc_destroy()
    (d/"regenerated_v3_manifest.json").write_text(json.dumps(dict(source="official C-Blosc2 v2.0.0a5",dll_sha256=hashlib.sha256(q.read_bytes()).hexdigest(),records=records),indent=2))
    print(len(records),"authentic v3 records")
if __name__=="__main__":main(sys.argv[1])
