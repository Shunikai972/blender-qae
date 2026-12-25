#include <OpenEXR/ImfChannelList.h>
#include <OpenEXR/ImfDeepFrameBuffer.h>
#include <OpenEXR/ImfDeepScanLineOutputPart.h>
#include <OpenEXR/ImfHeader.h>
#include <OpenEXR/ImfMultiPartOutputFile.h>
#include <OpenEXR/ImfPartType.h>
#include <OpenEXR/ImfPixelType.h>
#include <OpenEXR/ImfCompression.h>
#include <Imath/half.h>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <vector>

using namespace OPENEXR_IMF_NAMESPACE;
using namespace IMATH_NAMESPACE;

int main(int argc, char** argv) {
    if (argc < 2) {
        std::cerr << "usage: wave144_exr_gen <out.exr>\n";
        return 2;
    }
    const int W = 4, H = 2;

    // Part 0: RLE_COMPRESSION deep scanline with FLOAT Z + HALF A + UINT ID
    Header h0(W, H);
    h0.setType(DEEPSCANLINE);
    h0.setName("deep_rle");
    h0.compression() = RLE_COMPRESSION;
    h0.channels().insert("Z", Channel(FLOAT));
    h0.channels().insert("A", Channel(HALF));
    h0.channels().insert("ID", Channel(UINT));

    // Part 1: ZIPS_COMPRESSION deep scanline with FLOAT Z
    Header h1(W, H);
    h1.setType(DEEPSCANLINE);
    h1.setName("deep_zips");
    h1.compression() = ZIPS_COMPRESSION;
    h1.channels().insert("Z", Channel(FLOAT));

    Header headers[2] = {h0, h1};
    MultiPartOutputFile file(argv[1], headers, 2);

    // Build deterministic per-pixel samples (including empty pixel (1,0))
    std::vector<unsigned int> sc0(W * H, 0);
    std::vector<unsigned int> sc1(W * H, 0);
    std::vector<std::vector<float>> z0(W * H), z1(W * H);
    std::vector<std::vector<half>> a0(W * H);
    std::vector<std::vector<uint32_t>> id0(W * H);
    std::vector<float*> pz0(W * H), pz1(W * H);
    std::vector<half*> pa0(W * H);
    std::vector<uint32_t*> pid0(W * H);

    for (int y = 0; y < H; ++y) {
        for (int x = 0; x < W; ++x) {
            int i = y * W + x;
            unsigned int n = (x == 1 && y == 0) ? 0u : static_cast<unsigned int>((x + y) % 3 + 1);
            sc0[i] = n;
            sc1[i] = n;
            z0[i].resize(n); z1[i].resize(n); a0[i].resize(n); id0[i].resize(n);
            for (unsigned int s = 0; s < n; ++s) {
                z0[i][s] = 1.0f + 0.5f * static_cast<float>(x) + 2.0f * static_cast<float>(y) + 0.125f * static_cast<float>(s);
                z1[i][s] = 10.0f + static_cast<float>(i) * 0.25f + static_cast<float>(s);
                a0[i][s] = half(0.25f * static_cast<float>(s + 1));
                id0[i][s] = static_cast<uint32_t>(100 + i * 10 + s);
            }
            pz0[i] = n ? z0[i].data() : nullptr;
            pz1[i] = n ? z1[i].data() : nullptr;
            pa0[i] = n ? a0[i].data() : nullptr;
            pid0[i] = n ? id0[i].data() : nullptr;
        }
    }

    {
        DeepFrameBuffer fb;
        fb.insertSampleCountSlice(Slice(UINT, (char*)sc0.data(), sizeof(unsigned int), sizeof(unsigned int) * W));
        fb.insert("Z", DeepSlice(FLOAT, (char*)pz0.data(), sizeof(float*), sizeof(float*) * W, sizeof(float)));
        fb.insert("A", DeepSlice(HALF, (char*)pa0.data(), sizeof(half*), sizeof(half*) * W, sizeof(half)));
        fb.insert("ID", DeepSlice(UINT, (char*)pid0.data(), sizeof(uint32_t*), sizeof(uint32_t*) * W, sizeof(uint32_t)));
        DeepScanLineOutputPart p0(file, 0);
        p0.setFrameBuffer(fb);
        p0.writePixels(H);
    }
    {
        DeepFrameBuffer fb;
        fb.insertSampleCountSlice(Slice(UINT, (char*)sc1.data(), sizeof(unsigned int), sizeof(unsigned int) * W));
        fb.insert("Z", DeepSlice(FLOAT, (char*)pz1.data(), sizeof(float*), sizeof(float*) * W, sizeof(float)));
        DeepScanLineOutputPart p1(file, 1);
        p1.setFrameBuffer(fb);
        p1.writePixels(H);
    }
    std::cout << "OK\n";
    return 0;
}
