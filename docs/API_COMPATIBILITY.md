# Compatibilité API Blender (`bpy`, `bmesh`, `mathutils`) & Formats

- Opérateurs `bpy.ops` recensés dans Blender `5.2.2 LTS` : **2499**
- Collections `bpy.data` recensées : **40**
- Structures RNA `bpy.types` recensées : **4012**

## Stratégie de compatibilité

- Les identifiants d'opérateurs (`mesh.primitive_cube_add`, `mesh.bevel`, `object.modifier_add`, `object.transform_apply`, `object.join`, `render.render`) sont préservés dans `/mapping/operators.json` et exposés via `operator.search` / `operator.describe` / `operator.execute`.
- Les opérations exécutées nativement en Rust sont explicitement marquées `backend: "rust_native"`.
- Celles déléguées à Blender pendant la transition sont marquées `backend: "blender_bridge_temporary"`.
- Aucune exécution de script Python arbitraire n'est activée par défaut dans le serveur MCP.

## Formats d'import/export (`FileHandler`) découverts

| Identifiant | Libellé | Extensions | Import | Export |
| --- | --- | --- | --- | --- |
| `IMAGE_FH_drop_handler` | Open images | `.webp;.hdr;.j2c;.tga;.jpeg;.avif;.dpx;.psb;.tif;.tx;.cin;.jpg;.rgba;.sgi;.bmp;.png;.tiff;.jp2;.psd;.dds;.exr;.pdd;.rgb;.mv;.ogv;.flv;.avi;.mp4;.gif;.movie;.mpg;.vob;.m2t;.divx;.m2ts;.mpg2;.dv;.mts;.ogg;.mkv;.r3d;.webm;.xvid;.mov;.flc;.mpeg;.ts;.avs;.mxf;.m2v;.m4v;.wmv` | `image.open_images` | `` |
| `IO_FH_gltf2` | glTF 2.0 | `.glb;.gltf` | `import_scene.gltf` | `export_scene.gltf` |
| `IO_FH_svg_as_curves` | SVG as Curves | `.svg` | `import_curve.svg` | `` |
| `NODE_FH_image_node` | Image node | `.webp;.hdr;.j2c;.tga;.jpeg;.avif;.dpx;.psb;.tif;.tx;.cin;.jpg;.rgba;.sgi;.bmp;.png;.tiff;.jp2;.psd;.dds;.exr;.pdd;.rgb;.mv;.ogv;.flv;.avi;.mp4;.gif;.movie;.mpg;.vob;.m2t;.divx;.m2ts;.mpg2;.dv;.mts;.ogg;.mkv;.r3d;.webm;.xvid;.mov;.flc;.mpeg;.ts;.avs;.mxf;.m2v;.m4v;.wmv` | `node.add_image` | `` |
| `SEQUENCER_FH_image_strip` | Image strip | `.webp;.hdr;.j2c;.tga;.jpeg;.avif;.dpx;.psb;.tif;.tx;.cin;.jpg;.rgba;.sgi;.bmp;.png;.tiff;.jp2;.psd;.dds;.exr;.pdd;.rgb` | `SEQUENCER_OT_image_strip_add` | `` |
| `SEQUENCER_FH_movie_strip` | Movie strip | `.mv;.ogv;.flv;.avi;.mp4;.gif;.movie;.mpg;.vob;.m2t;.divx;.m2ts;.mpg2;.dv;.mts;.ogg;.mkv;.r3d;.webm;.xvid;.mov;.flc;.mpeg;.ts;.avs;.mxf;.m2v;.m4v;.wmv` | `SEQUENCER_OT_movie_strip_add` | `` |
| `SEQUENCER_FH_sound_strip` | Sound strip | `.m4a;.mka;.wav;.flac;.ac3;.wma;.eac3;.aac;.aif;.ogg;.opus;.oga;.mp2;.mp3;.aiff` | `SEQUENCER_OT_sound_strip_add` | `` |
| `VIEW3D_FH_camera_background_image` | Add camera background image | `.webp;.hdr;.j2c;.tga;.jpeg;.avif;.dpx;.psb;.tif;.tx;.cin;.jpg;.rgba;.sgi;.bmp;.png;.tiff;.jp2;.psd;.dds;.exr;.pdd;.rgb;.mv;.ogv;.flv;.avi;.mp4;.gif;.movie;.mpg;.vob;.m2t;.divx;.m2ts;.mpg2;.dv;.mts;.ogg;.mkv;.r3d;.webm;.xvid;.mov;.flc;.mpeg;.ts;.avs;.mxf;.m2v;.m4v;.wmv` | `VIEW3D_OT_camera_background_image_add` | `` |
| `VIEW3D_FH_empty_image` | Add empty image | `.webp;.hdr;.j2c;.tga;.jpeg;.avif;.dpx;.psb;.tif;.tx;.cin;.jpg;.rgba;.sgi;.bmp;.png;.tiff;.jp2;.psd;.dds;.exr;.pdd;.rgb;.mv;.ogv;.flv;.avi;.mp4;.gif;.movie;.mpg;.vob;.m2t;.divx;.m2ts;.mpg2;.dv;.mts;.ogg;.mkv;.r3d;.webm;.xvid;.mov;.flc;.mpeg;.ts;.avs;.mxf;.m2v;.m4v;.wmv` | `OBJECT_OT_empty_image_add` | `` |
| `VIEW3D_FH_vdb_volume` | OpenVDB volume | `.vdb` | `OBJECT_OT_volume_import` | `` |
