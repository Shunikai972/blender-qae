use aether_sequencer::avi_w2::AviMovie;
use aether_sequencer::modal_w2::{duplicate_move, select_all, select_handles, HandleSelection};
use aether_sequencer::{SequenceTimeline, Strip, StripKind};
use std::collections::BTreeSet;
use std::fs;

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn color_strip(name: &str, ch: u32, start: i32, dur: i32, locked: bool) -> Strip {
    Strip {
        name: name.into(),
        kind: StripKind::Color,
        channel: ch,
        frame_start: start,
        frame_duration: dur,
        opacity: 0.75,
        source_ref: "color:0.25,0.5,0.75".into(),
        muted: false,
        locked,
    }
}

fn fmt_str_set(set: &BTreeSet<String>) -> String {
    let inner: Vec<String> = set.iter().map(|s| format!("\"{s}\"")).collect();
    format!("[{}]", inner.join(","))
}

fn fmt_strips(tl: &SequenceTimeline) -> String {
    let inner: Vec<String> = tl
        .strips
        .iter()
        .map(|s| {
            format!(
                "{{\"name\":\"{}\",\"ch\":{},\"start\":{},\"end\":{},\"opacity\":{:.6}}}",
                s.name,
                s.channel,
                s.frame_start,
                s.frame_end(),
                s.opacity
            )
        })
        .collect();
    format!("[{}]", inner.join(","))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // AVI decode mode: w282_vse avi <path1> <path2> ...
    if args.first().map(String::as_str) == Some("avi") {
        let mut items = Vec::new();
        let mut bad_guards = [false; 4];
        for (idx, path) in args[1..].iter().enumerate() {
            let bytes = fs::read(path).expect("read avi");
            if idx == 0 {
                // Guards on first valid AVI
                bad_guards[0] = AviMovie::decode(&bytes[..bytes.len() - 1]).is_err();
                let mut b32 = bytes.clone();
                let p_strf = b32.windows(4).position(|w| w == b"strf").unwrap();
                b32[p_strf + 8 + 14] = 32;
                bad_guards[1] = AviMovie::decode(&b32).is_err();
                let mut b2 = bytes.clone();
                let p_avih = b2.windows(4).position(|w| w == b"avih").unwrap();
                b2[p_avih + 8 + 24..p_avih + 8 + 28].copy_from_slice(&2u32.to_le_bytes());
                bad_guards[2] = AviMovie::decode(&b2).is_err();
                let mut ba = bytes.clone();
                let p_db = ba.windows(4).position(|w| w == b"00db").unwrap();
                ba[p_db..p_db + 4].copy_from_slice(b"01wb");
                bad_guards[3] = AviMovie::decode(&ba).is_err();
            }
            let m = AviMovie::decode(&bytes).expect("decode avi");
            let mut orig_hex = Vec::new();
            let mut filt_hex = Vec::new();
            for f in 0..m.frame_count() {
                orig_hex.push(format!("\"{}\"", hex(&m.rgb_frame(f, false).unwrap())));
                filt_hex.push(format!("\"{}\"", hex(&m.rgb_frame(f, true).unwrap())));
            }
            items.push(format!(
                "{{\"path\":\"{}\",\"w\":{},\"h\":{},\"fps\":{:.6},\"frames\":{},\"orig\":[{}],\"filt\":[{}]}}",
                path.replace('\\', "/"),
                m.width,
                m.height,
                m.fps(),
                m.frame_count(),
                orig_hex.join(","),
                filt_hex.join(",")
            ));
        }
        println!(
            "{{\"avis\":[{}],\"bad_guards\":[{},{},{},{}]}}",
            items.join(","),
            bad_guards[0],
            bad_guards[1],
            bad_guards[2],
            bad_guards[3]
        );
        return;
    }

    // Timeline queries
    let mut tl = SequenceTimeline::new(24.0);
    tl.add_strip(color_strip("A", 3, 1, 10, false));
    tl.add_strip(color_strip("B", 1, 5, 10, false));
    tl.add_strip(color_strip("C", 2, 11, 5, false));
    let active_f5: Vec<String> = tl
        .active_strips_at(5)
        .iter()
        .map(|s| format!("\"{}\"", s.name))
        .collect();
    let active_f11: Vec<String> = tl
        .active_strips_at(11)
        .iter()
        .map(|s| format!("\"{}\"", s.name))
        .collect();
    let active_f16: Vec<String> = tl
        .active_strips_at(16)
        .iter()
        .map(|s| format!("\"{}\"", s.name))
        .collect();
    let cuts: Vec<String> = tl.cut_frames().iter().map(i32::to_string).collect();

    // duplicate_move + guards
    let mut tl_dup = SequenceTimeline::new(24.0);
    tl_dup.add_strip(color_strip("Color.001", 1, 1, 10, false));
    tl_dup.add_strip(color_strip("Other", 2, 3, 10, false));
    let dup_res = duplicate_move(
        &tl_dup,
        &BTreeSet::from(["Color.001".into(), "Other".into()]),
        20,
        1,
    )
    .unwrap();
    let dup_overlap_err =
        duplicate_move(&tl_dup, &BTreeSet::from(["Color.001".into()]), 0, 0).is_err();
    let mut tl_lock = SequenceTimeline::new(24.0);
    tl_lock.add_strip(color_strip("L", 1, 1, 10, true));
    let dup_locked_err = duplicate_move(&tl_lock, &BTreeSet::from(["L".into()]), 20, 0).is_err();
    let mut tl_media = SequenceTimeline::new(24.0);
    tl_media.add_strip(Strip {
        name: "M".into(),
        kind: StripKind::Movie,
        channel: 1,
        frame_start: 1,
        frame_duration: 10,
        opacity: 1.0,
        source_ref: "x.avi".into(),
        muted: false,
        locked: false,
    });
    let dup_media_err = duplicate_move(&tl_media, &BTreeSet::from(["M".into()]), 20, 0).is_err();

    // select_handles across all 6 modes
    let mut tl_h = SequenceTimeline::new(24.0);
    tl_h.add_strip(color_strip("L", 1, 1, 10, false));
    tl_h.add_strip(color_strip("C", 1, 11, 10, false));
    tl_h.add_strip(color_strip("R", 1, 21, 10, false));
    tl_h.add_strip(color_strip("Far", 1, 31, 10, false));
    tl_h.add_strip(color_strip("Ch2", 2, 21, 10, false));
    let base_sel = HandleSelection {
        strips: BTreeSet::from(["C".into()]),
        left: BTreeSet::new(),
        right: BTreeSet::new(),
    };
    let mut h_json = Vec::new();
    for side in [
        "LEFT",
        "RIGHT",
        "BOTH",
        "LEFT_NEIGHBOR",
        "RIGHT_NEIGHBOR",
        "BOTH_NEIGHBORS",
    ] {
        let out = select_handles(&tl_h, &base_sel, side).unwrap();
        h_json.push(format!(
            "\"{side}\":{{\"strips\":{},\"left\":{},\"right\":{}}}",
            fmt_str_set(&out.strips),
            fmt_str_set(&out.left),
            fmt_str_set(&out.right)
        ));
    }

    // select_all modes
    let sel_b = HandleSelection {
        strips: BTreeSet::from(["C".into()]),
        left: BTreeSet::from(["C".into()]),
        right: BTreeSet::new(),
    };
    let empty_sel = HandleSelection::default();
    let sa_sel = select_all(&tl_h, &sel_b, "SELECT").unwrap();
    let sa_desel = select_all(&tl_h, &sel_b, "DESELECT").unwrap();
    let sa_inv = select_all(&tl_h, &sel_b, "INVERT").unwrap();
    let sa_tog_nonempty = select_all(&tl_h, &sel_b, "TOGGLE").unwrap();
    let sa_tog_empty = select_all(&tl_h, &empty_sel, "TOGGLE").unwrap();

    println!(
        "{{\
\"timeline\":{{\"active_f5\":[{}],\"active_f11\":[{}],\"active_f16\":[{}],\"total_dur\":{},\"cuts\":[{}]}},\
\"dup\":{{\"strips\":{},\"copy_c1\":\"{}\",\"copy_other\":\"{}\",\"overlap_err\":{dup_overlap_err},\"locked_err\":{dup_locked_err},\"media_err\":{dup_media_err}}},\
\"handles\":{{{}}},\
\"select_all\":{{\"SELECT\":{},\"DESELECT\":{},\"INVERT\":{},\"TOGGLE_NONEMPTY\":{},\"TOGGLE_EMPTY\":{}}}\
}}",
        active_f5.join(","),
        active_f11.join(","),
        active_f16.join(","),
        tl.total_duration_frames(),
        cuts.join(","),
        fmt_strips(&dup_res.timeline),
        dup_res.copies["Color.001"],
        dup_res.copies["Other"],
        h_json.join(","),
        fmt_str_set(&sa_sel.strips),
        fmt_str_set(&sa_desel.strips),
        fmt_str_set(&sa_inv.strips),
        fmt_str_set(&sa_tog_nonempty.strips),
        fmt_str_set(&sa_tog_empty.strips),
    );
}
