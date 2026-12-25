// Isolate the native Open Image Denoise runtime from the safe Rust workspace.
// Legacy packet: width, height, sRGB RGBA8. HDR packet: width | 0x80000000,
 // height, flags, linear float RGB and optional float RGB albedo/normal planes.
#include <OpenImageDenoise/oidn.h>
#include <cstdio>
#include <cstdint>
#include <vector>
#include <algorithm>
#include <cmath>
#include <io.h>
#include <fcntl.h>

static bool failed(OIDNDevice device) {
    const char* message = nullptr;
    if (oidnGetDeviceError(device, &message) == OIDN_ERROR_NONE) return false;
    std::fprintf(stderr, "OIDN: %s\n", message ? message : "device error");
    return true;
}
int main() {
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    uint32_t dims[2];
    if (std::fread(dims, sizeof(uint32_t), 2, stdin) != 2) return 1;
    const bool hdr = (dims[0] & 0x80000000u) != 0;
    dims[0] &= 0x7fffffffu;
    uint32_t flags = 0;
    if (hdr && (std::fread(&flags, 4, 1, stdin) != 1 || (flags != 0 && flags != 1 && flags != 3))) return 11;
    const size_t count = size_t(dims[0])*dims[1];
    if (!count || count > 16777216) return 2;
    std::vector<unsigned char> bytes;
    std::vector<float> input(count*3), output(count*3), albedo, normal;
    auto read_plane = [count](std::vector<float>& plane, float lo, float hi) {
        plane.resize(count*3);
        if (std::fread(plane.data(),sizeof(float),plane.size(),stdin) != plane.size()) return false;
        return std::all_of(plane.begin(),plane.end(),[lo,hi](float v){
            return std::isfinite(v) && v >= lo && v <= hi;
        });
    };
    if (hdr) {
        if (!read_plane(input,0.f,INFINITY)) return 3;
        if ((flags & 1) && !read_plane(albedo,0.f,1.f)) return 12;
        if ((flags & 2) && !read_plane(normal,-1.f,1.f)) return 13;
    } else {
        bytes.resize(count*4);
        if (std::fread(bytes.data(),4,count,stdin)!=count) return 3;
        for (size_t i=0; i<count; ++i)
            for (size_t c=0; c<3; ++c) input[3*i+c]=bytes[4*i+c]/255.f;
    }
    auto device = oidnNewDevice(OIDN_DEVICE_TYPE_CPU);
    if (!device) return 4;
    oidnSetDeviceInt(device,"numThreads",4);
    oidnCommitDevice(device);
    if (failed(device)) return 5;
    auto filter=oidnNewFilter(device,"RT");
    if (!filter) return 6;
    oidnSetSharedFilterImage(filter,"color",input.data(),OIDN_FORMAT_FLOAT3,dims[0],dims[1],0,0,0);
    oidnSetSharedFilterImage(filter,"output",output.data(),OIDN_FORMAT_FLOAT3,dims[0],dims[1],0,0,0);
    if (flags & 1) oidnSetSharedFilterImage(filter,"albedo",albedo.data(),OIDN_FORMAT_FLOAT3,dims[0],dims[1],0,0,0);
    if (flags & 2) oidnSetSharedFilterImage(filter,"normal",normal.data(),OIDN_FORMAT_FLOAT3,dims[0],dims[1],0,0,0);
    oidnSetFilterBool(filter,"srgb",!hdr);
    oidnSetFilterBool(filter,"hdr",hdr);
    oidnCommitFilter(filter);
    if (failed(device)) return 7;
    oidnExecuteFilter(filter);
    if (failed(device)) return 8;
    oidnReleaseFilter(filter);
    oidnReleaseDevice(device);
    if (hdr) {
        for (float v : output) if (!std::isfinite(v)) return 9;
        return std::fwrite(output.data(),sizeof(float),output.size(),stdout)==output.size() ? 0 : 10;
    }
    for (size_t i=0; i<count; ++i)
        for (size_t c=0; c<3; ++c) {
            float v=output[3*i+c];
            if (!std::isfinite(v)) return 9;
            bytes[4*i+c]=static_cast<unsigned char>(std::lround(255*std::clamp(v,0.f,1.f)));
        }
    return std::fwrite(bytes.data(), 4, count, stdout)==count ? 0 : 10;
}
