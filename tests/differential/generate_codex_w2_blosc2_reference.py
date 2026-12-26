"""Generate independent Blosc2 chunks with explicit local official C-Blosc2 reference DLL.

No DLL is installed or loaded by AETHER. The native tests use only saved chunk bytes.
"""
import ctypes as C,struct,hashlib,json,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
def data(pattern,n):
    if pattern=="regular":return bytes((i//4)%131 for i in range(n))
    if pattern=="planes":return b"".join(struct.pack("<I",0x7f000000|(i%131)) for i in range(n//4))
    if pattern=="zeros":return bytes(n)
    if pattern=="value":return b"\x7f\x12\x00\x19"*(n//4)
    if pattern=="memcpy":return bytes((((i*73+19)^((i>>3)*151))&255) for i in range(n))
    raise ValueError(pattern)
def main(dllpath):
    dllpath=Path(dllpath).resolve();dll=C.CDLL(str(dllpath))
    dll.blosc2_init();dll.blosc2_get_version_string.restype=C.c_char_p
    version=dll.blosc2_get_version_string().decode()
    dll.blosc1_set_compressor.argtypes=[C.c_char_p];dll.blosc1_set_compressor.restype=C.c_int
    dll.blosc2_set_nthreads(1);dll.blosc1_set_blocksize(4096)
    dll.blosc2_compress.argtypes=[C.c_int,C.c_int,C.c_int32,C.c_void_p,C.c_int32,C.c_void_p,C.c_int32];dll.blosc2_compress.restype=C.c_int
    dll.blosc2_decompress.argtypes=[C.c_void_p,C.c_int32,C.c_void_p,C.c_int32];dll.blosc2_decompress.restype=C.c_int
    out=ROOT/"tests/fixtures_codex_w2_volumes/blosc2";out.mkdir(parents=True,exist_ok=True)
    records=[]
    specs=[(c,f,p,5,65536+148) for c in ["lz4","zlib","zstd"] for f in [0,1,2] for p in ["regular","planes"]]+[("lz4",1,"zeros",5,65536),("lz4",1,"value",5,65536),("lz4",0,"memcpy",0,2052)]
    for codec,f,pattern,level,n in specs:
        assert dll.blosc1_set_compressor(codec.encode())>=0
        raw=data(pattern,n);dst=C.create_string_buffer(n+32);src=C.create_string_buffer(raw);size=dll.blosc2_compress(level,f,4,src,n,dst,len(dst))
        assert size>0 and size<=len(dst)
        b=dst.raw[:size];ref=C.create_string_buffer(n);assert dll.blosc2_decompress(dst,size,ref,n)==n and ref.raw==raw
        name=f"v{b[0]}_{codec}_f{f}_{pattern}.bin";target=out/name;assert not target.exists(),target;target.write_bytes(b)
        records.append(dict(path=name,version=b[0],codec=codec,filter=f,pattern=pattern,n=n,bytes=size,sha256=hashlib.sha256(b).hexdigest(),raw_sha256=hashlib.sha256(raw).hexdigest(),header=b[:32].hex()))
    dll.blosc2_destroy()
    (out/"reference_manifest.json").write_text(json.dumps(dict(c_blosc2=version,dll_sha256=hashlib.sha256(dllpath.read_bytes()).hexdigest(),source="official PyPI python-blosc2 wheel 2.7.1, extract libblosc2.dll only",records=records),indent=2))
    print(version,len(records),sum(x["bytes"] for x in records),"bytes")
if __name__=="__main__":main(sys.argv[1])
