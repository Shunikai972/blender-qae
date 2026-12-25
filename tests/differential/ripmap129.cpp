// Write trusted reference files with the OpenEXR SDK in Blender's dependency tree.
#include <OpenEXR/ImfTiledRgbaFile.h>
#include <vector>
#include <cstdio>

int main(int argc,char** argv){
    if(argc!=3) return 1;
    for(int mode=0;mode<2;++mode){
        Imf::TiledRgbaOutputFile out(argv[1+mode],19,11,8,4,Imf::RIPMAP_LEVELS,
                                    mode?Imf::ROUND_UP:Imf::ROUND_DOWN);
        for(int y=0;y<out.numYLevels();++y){
            for(int x=0;x<out.numXLevels();++x){
                int w=out.levelWidth(x), h=out.levelHeight(y);
                std::vector<Imf::Rgba> pixels(w*h);
                for(int j=0;j<h;++j)
                    for(int i=0;i<w;++i)
                        pixels[j*w+i]=Imf::Rgba(x,y,i+32*j,1);
                out.setFrameBuffer(pixels.data(),1,w);
                out.writeTiles(0,out.numXTiles(x)-1,0,out.numYTiles(y)-1,x,y);
                std::printf("%d %d %d %d %d\n",mode,x,y,w,h);
            }
        }
    }
}
