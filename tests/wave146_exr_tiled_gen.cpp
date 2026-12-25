#include <OpenEXR/ImfChannelList.h>
#include <OpenEXR/ImfDeepFrameBuffer.h>
#include <OpenEXR/ImfDeepTiledOutputPart.h>
#include <OpenEXR/ImfHeader.h>
#include <OpenEXR/ImfMultiPartOutputFile.h>
#include <OpenEXR/ImfPartType.h>
#include <OpenEXR/ImfPixelType.h>
#include <OpenEXR/ImfCompression.h>
#include <OpenEXR/ImfTileDescription.h>
#include <Imath/half.h>
#include <cstdint>
#include <iostream>
#include <vector>

using namespace OPENEXR_IMF_NAMESPACE;
using namespace IMATH_NAMESPACE;

int main(int argc, char** argv) {
    if (argc < 2) {
        std::cerr << "usage: wave146_exr_tiled_gen <out.exr>\n";
        return 2;
    }
    const int W = 4, H = 3, TW = 3, TH = 2; // Exercises partial right (1x2) and bottom (3x1, 1x1) edge tiles!

    Header h0(W, H);
    h0.setType(DEEPTILE);
    h0.setName("deeptile_none");
    h0.compression() = NO_COMPRESSION;
    h0.setTileDescription(TileDescription(TW, TH, ONE_LEVEL));
    h0.channels().insert("Z", Channel(FLOAT));
    h0.channels().insert("A", Channel(HALF));
    h0.channels().insert("ID", Channel(UINT));

    Header h1(W, H);
    h1.setType(DEEPTILE);
    h1.setName("deeptile_zips");
    h1.compression() = ZIPS_COMPRESSION;
    h1.setTileDescription(TileDescription(TW, TH, ONE_LEVEL));
    h1.channels().insert("Z", Channel(FLOAT));

    Header headers[2] = {h0, h1};
    MultiPartOutputFile file(argv[1], headers, 2);

    std::vector<unsigned int> sc(W * H, 0);
    std::vector<std::vector<float>> z0(W * H), z1(W * H);
    std::vector<std::vector<half>> a0(W * H);
    std::vector<std::vector<uint32_t>> id0(W * H);
    std::vector<float*> pz0(W * H), pz1(W * H);
    std::vector<half*> pa0(W * H);
    std::vector<uint32_t*> pid0(W * H);

    for (int y = 0; y < H; ++y) {
        for (int x = 0; x < W; ++x) {
            int i = y * W + x;
            unsigned int n = (x == 3 && y == 2) ? 0u : static_cast<unsigned int>((x + y * 2) % 3 + 1);
            sc[i] = n;
            z0[i].resize(n); z1[i].resize(n); a0[i].resize(n); id0[i].resize(n);
            for (unsigned int s = 0; s < n; ++s) {
                z0[i][s] = 2.0f + 0.25f * x + 1.5f * y + 0.5f * s;
                z1[i][s] = 5.0f + 0.125f * i + static_cast<float>(s);
                a0[i][s] = half(0.5f * static_cast<float>(s + 1));
                id0[i][s] = static_cast<uint32_t>(500 + i * 7 + s);
            }
            pz0[i] = n ? z0[i].data() : nullptr;
            pz1[i] = n ? z1[i].data() : nullptr;
            pa0[i] = n ? a0[i].data() : nullptr;
            pid0[i] = n ? id0[i].data() : nullptr;
        }
    }

    {
        DeepFrameBuffer fb;
        fb.insertSampleCountSlice(Slice(UINT, (char*)sc.data(), sizeof(unsigned int), sizeof(unsigned int) * W));
        fb.insert("Z", DeepSlice(FLOAT, (char*)pz0.data(), sizeof(float*), sizeof(float*) * W, sizeof(float)));
        fb.insert("A", DeepSlice(HALF, (char*)pa0.data(), sizeof(half*), sizeof(half*) * W, sizeof(half)));
        fb.insert("ID", DeepSlice(UINT, (char*)pid0.data(), sizeof(uint32_t*), sizeof(uint32_t*) * W, sizeof(uint32_t)));
        DeepTiledOutputPart p0(file, 0);
        p0.setFrameBuffer(fb);
        p0.writeTiles(0, p0.numXTiles() - 1, 0, p0.numYTiles() - 1);
    }
    {
        DeepFrameBuffer fb;
        fb.insertSampleCountSlice(Slice(UINT, (char*)sc.data(), sizeof(unsigned int), sizeof(unsigned int) * W));
        fb.insert("Z", DeepSlice(FLOAT, (char*)pz1.data(), sizeof(float*), sizeof(float*) * W, sizeof(float)));
        DeepTiledOutputPart p1(file, 1);
        p1.setFrameBuffer(fb);
        p1.writeTiles(0, p1.numXTiles() - 1, 0, p1.numYTiles() - 1);
    }
    std::cout << "OK\n";
    return 0;
}
