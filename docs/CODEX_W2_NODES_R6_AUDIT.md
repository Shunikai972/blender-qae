# R6 preparation: dynamic sockets, exact vector types, and menu identity

Status: Blender-only probes and source audit; **no native R6 result or completion claimed**. Blender 5.2.2 d13f752e3b9c. The R5 native sources remain frozen until the coordinator's explicit next-cycle GO.

## Runtime facts

- FunctionNodeInputIntVector has 2D and 3D only. Setting dimensions 4 yields 3; its upstream multifunc switch handles int2/int3. FunctionNodeInputVector supports float2/3/4.
- Runtime RNA assignment is the oracle, not the static enum. Store Named Attribute rejects INT32_2D; Function Compare rejects INT_VECTOR and MENU (also ROTATION/MATRIX). Geometry links from IntVector2D to Store INT/Vector and IntVector3D to Store Vector are explicitly invalid. The observed zeros are **not** valid integer-vector outputs.
- Float2 and Float3 are observable via StoreNamedAttribute; FLOAT4 mesh storage has a float3 input socket and drops W. The real compositor is a better observer: using InputVector 4D as Blank Image Color produces exact RGBA [.125,.25,.5,.75] in raw float EXR.
- InputIntVector 2D as actual CompositorNodeBlankImage Size uses typed valid links: [7,5] creates an EXR dataWindow of 7x5, [-3,4] creates 1x4. 1x1 does not generate a File Output EXR; retain this limitation, do not report an absent image as success. InputIntVector 3D as actual Blank Image Color gives [1,-3,7,1]; [16777221,17,-71] gives [16777220,17,-71,1] at the explicit float color conversion. That observation does not prove integer low-bit preservation; native roundtrip tests must independently preserve all signed i32 components.
- Format String accepts actual format_items.new(socket_type,name) for INT/FLOAT/STRING, with stable Item_0/Item_1/Item_2 IDs. Reordering [2,0,1] changes positional placeholder order but preserves links and IDs. Blender emits correct output for single nested dynamic width or precision; combined dynamic width and precision `{Value:{Width}.{Prec}f}` clears output due to error (witness is exact empty only, no successful formatting claimed). Invalid patterns must give a native diagnostic, not a fake successful string.
- InputMenu connects to a real GeometryNodeMenuSwitch INT, dynamically resolves menu enum items, then accepts Alpha/Beta/Gamma. Stable IDs after reorder [Item_2,Item_0,Item_1]; removal leaves [Item_2,Item_0]. Values 31,53,-12 and eight tested branch boolean patterns match only the selected identifier.

Probe `tests/differential/verify_codex_w2_nodes_r6.py --oracle-only` contains 37 GN observations, five actual CPU compositor observations. 19 positive format strings and one expected invalid dynamic pattern; eight complete menu probes. Six GN integer-vector links are deliberately invalid contextual observations, not parities, and the 4D GN conversion observes only three components. All actual probes run without reading generated user assets.

## Native additive contract proposed

- Add fixed `Vec2([f64;2]), Vec4([f64;4]), IntVec2([i32;2]), IntVec3([i32;3])` and `Menu { selected:i32, items:Vec<MenuItem{id:i32,name:String}> }`. No fake int4 variant for the actual constant node. Existing Vec3 and JSON encodings stay unchanged. Float output narrowed to Blender f32 values, integer values exact signed i32.
- Add matching ListElementKind and graph Kind; validate finite floats, item schemas, selected ID, homogeneous menu lists, item/name/byte work budgets, serde roundtrip and graph/BakeStore. Existing CatalogValue references outside aether_nodes are in aether_cli/src/main.rs and examples/wave86.rs, wildcard matches checked; no other crate source changes expected. Audit again after patch.
- MenuSwitch takes a typed Menu and explicit ordered Item IDs/Item Names of the destination schema; values keyed by stable Item_n. Schema mismatch/missing branch errors. This is eager graph evaluation, not a claim Blender's arbitrary lazy fields or editor context.
- Format String takes Format and ordered Item IDs/Item Names plus typed Item_n values. Named, positional, auto, escaped braces, dynamic width/precision, common int and float formatting/path hashes and bounded strings; unsupported or invalid syntax gives InvalidInput, never appends a made-up 0.
- Public graph SocketItemCollection (ordered Vec, stable id, next_identifier, active identity, Kind) with add/remove/rename/move_index/move_active. Identity is not display order; moving does not mutate Wire.port. Bounded and validated, boundary moves no-op. A6 must supply real node/editor context in MCP, no fake active editor. Interface panels are a separate tree model.
- No changes to aether_render/aether_materials or Gemini code. R6 is a native graph tranche, not an assertion of all Function node modes or full Blender class parity.

