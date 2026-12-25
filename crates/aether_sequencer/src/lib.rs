#![forbid(unsafe_code)]
//! Video Sequence Editor (VSE) timeline modeled on Blender `source/blender/sequencer/`.

pub mod modal_w2;
pub mod avi_w2;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StripKind {
    Scene,
    Image,
    Movie,
    Color,
    Audio,
    Crossfade,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub name: String,
    pub kind: StripKind,
    pub channel: u32,
    pub frame_start: i32,
    pub frame_duration: i32,
    pub opacity: f32,
    pub source_ref: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
}

impl Strip {
    pub fn frame_end(&self) -> i32 {
        self.frame_start + self.frame_duration
    }

    pub fn is_active_at(&self, frame: i32) -> bool {
        frame >= self.frame_start && frame < self.frame_end()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SequenceTimeline {
    pub fps: f64,
    pub strips: Vec<Strip>,
}

impl SequenceTimeline {
    pub fn new(fps: f64) -> Self {
        Self { fps, strips: Vec::new() }
    }

    pub fn add_strip(&mut self, strip: Strip) {
        self.strips.push(strip);
    }

    pub fn active_strips_at(&self, frame: i32) -> Vec<&Strip> {
        let mut active: Vec<&Strip> = self.strips.iter().filter(|s| s.is_active_at(frame)).collect();
        active.sort_by_key(|s| s.channel);
        active
    }

    pub fn total_duration_frames(&self) -> i32 {
        self.strips.iter().map(|s| s.frame_end()).max().unwrap_or(0)
    }

    pub fn cut_frames(&self) -> Vec<i32> {
        let mut cuts: Vec<i32> = self.strips.iter().flat_map(|s| [s.frame_start, s.frame_end()]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_queries_active_strips_and_cuts() {
        let mut tl = SequenceTimeline::new(24.0);
        tl.add_strip(Strip { name: "Shot1".into(), kind: StripKind::Scene, channel: 1, frame_start: 1, frame_duration: 48, opacity: 1.0, source_ref: "shot:1".into(), muted: false, locked: false });
        tl.add_strip(Strip { name: "Audio1".into(), kind: StripKind::Audio, channel: 2, frame_start: 1, frame_duration: 100, opacity: 1.0, source_ref: "audio:1".into(), muted: false, locked: false });
        assert_eq!(tl.active_strips_at(10).len(), 2);
        assert_eq!(tl.active_strips_at(60).len(), 1);
        assert_eq!(tl.total_duration_frames(), 101);
        assert_eq!(tl.cut_frames(), vec![1, 49, 101]);
    }
}
