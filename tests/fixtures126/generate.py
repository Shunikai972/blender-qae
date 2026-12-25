"""Recreate independent codec fixtures with blosc 1.11.4, OpenEXR 3.5.5 and NumPy."""
from pathlib import Path
import blosc
import OpenEXR as ex
import numpy as np

ROOT = Path(__file__).resolve().parent
blosc.set_blocksize(4096)
blosc.set_nthreads(1)
for codec in ["lz4", "zstd"]:
    raw = bytes((x // 4) % 131 for x in range(65536))
    encoded = blosc.compress(raw, 4, shuffle=blosc.BITSHUFFLE, cname=codec)
    assert blosc.decompress(encoded) == raw
    (ROOT / (codec + ".bin")).write_bytes(encoded)

for tiled in [False, True]:
    for zip_enabled in [False, True]:
        header = {"type": ex.deeptile if tiled else ex.deepscanline,
                  "compression": ex.ZIPS_COMPRESSION if zip_enabled else ex.NO_COMPRESSION}
        if tiled:
            tiles = ex.TileDescription()
            tiles.xSize = 7
            tiles.ySize = 2
            header["tiles"] = tiles
        channels = {}
        for name in ["Z", "A"]:
            ar = np.empty((3, 16), dtype=object)
            for y, x in np.ndindex(ar.shape):
                n = (x+y) % 3
                if n:
                    ar[y, x] = np.full(n, x+y*16 if name == "Z" else 0.5,
                                       dtype=np.float32 if name == "Z" else np.float16)
            channels[name] = ar
        path = ROOT / f"deep{int(tiled)}{int(zip_enabled)}.exr"
        ex.File(header, channels).write(str(path))
