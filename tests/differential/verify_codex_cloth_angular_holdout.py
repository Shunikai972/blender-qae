"""Second, non-cubic oracle: no change to physical coefficients or thresholds to fit its output."""
import verify_codex_cloth_angular as oracle

def main():
    src=oracle.SCRIPT
    assert src.count("    ob=bpy.context.active_object")==1
    assert src.count("s.quality=5")==1
    src=src.replace("    ob=bpy.context.active_object","""    ob=bpy.context.active_object
    # Change rest geometry rather than applying a transform after simulation.
    # An anisotropic, sheared box breaks cubic symmetry.
    for vt in ob.data.vertices:
        x,y,z=vt.co
        vt.co=(.70*x+.13*z,.85*y-.10*x,.60*z+.05*y)
    ob.data.update()""")
    src=src.replace("s.quality=5","s.quality=4;s.time_scale=.55;s.bending_stiffness=.82;s.bending_damping=.24;s.compression_stiffness=11.;s.shear_stiffness=8.")
    oracle.SCRIPT=src
    oracle.OUT=oracle.ROOT/'mapping/codex_cloth_angular_holdout_report.json'
    return oracle.main()
if __name__=="__main__":raise SystemExit(main())
