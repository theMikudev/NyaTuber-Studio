//! Optional baked greeting. All channels use absolute glTF values at one
//! clock time, so seeking, pausing and replaying never integrate offsets.
use super::{index, Face, Motion, Rig};
use glam::{Quat, Vec3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const NAME: &str = "AOI | 07 Pfoten";

pub(super) struct Greeting {
    duration: f64,
    tracks: Vec<Track>,
    baked_hair: bool,
}

struct Track {
    times: Arc<[f32]>,
    values: Arc<[f32]>,
    target: Target,
}

enum Target {
    Rotation(usize),
    Translation(usize),
    Weights(Vec<Weight>),
}

struct Weight {
    column: usize,
    key: String,
    iris: Option<usize>,
}

impl Weight {
    fn gain(&self, motion: &Motion, face: &Face) -> f32 {
        if let Some(i) = self.iris {
            // The authored clip already includes the default 97% travel.
            return face.gain * (face.strengths[i] / 0.97);
        }
        match self.key.as_str() {
            "TorsoDown" | "TorsoUp" => motion.gain("Brust"),
            "BellyDown" | "BellyUp" => motion.gain("Bauch"),
            "ThighDown.L" | "ThighUp.L" | "ThighDown.R" | "ThighUp.R" => {
                motion.gain("Oberschenkel")
            }
            _ => 1.,
        }
    }
}

impl Greeting {
    // format::geometry has already validated indices, data types, lengths
    // and strictly increasing times. Ignore unrelated or unsupported clips.
    pub(super) fn read(
        doc: &Value,
        owners: &HashMap<String, (String, usize)>,
        mut load: impl FnMut(usize) -> Vec<f32>,
    ) -> Option<Self> {
        let clip = doc["animations"]
            .as_array()?
            .iter()
            .find(|c| c["name"] == NAME)?;
        let joints: HashMap<_, _> = doc["skins"][0]["joints"]
            .as_array()?
            .iter()
            .enumerate()
            .map(|(i, n)| (index(n), i))
            .collect();
        // Shared samplers and time grids keep a single copy of each accessor.
        let mut arrays = HashMap::<usize, Arc<[f32]>>::new();
        let mut data = |id| Arc::clone(arrays.entry(id).or_insert_with(|| load(id).into()));
        let mut rotations = HashSet::new();
        let mut signals = HashSet::new();
        let mut duration = 0_f32;
        let mut tracks = Vec::new();
        let mut baked_hair = false;
        for channel in clip["channels"].as_array()? {
            let sampler = &clip["samplers"][index(&channel["sampler"])];
            if sampler.get("interpolation").is_some_and(|s| s != "LINEAR") {
                return None;
            }
            let output = index(&sampler["output"]);
            let values = data(output);
            let target = &channel["target"];
            let node = index(&target["node"]);
            let target = match target["path"].as_str()? {
                "rotation" => {
                    baked_hair |= doc["nodes"][node]["extras"].get("hairFlow").is_some();
                    if rotations.insert(output)
                        && values
                            .chunks_exact(4)
                            .any(|v| !(0.5..=2.).contains(&Quat::from_slice(v).length_squared()))
                    {
                        return None;
                    }
                    Target::Rotation(*joints.get(&node)?)
                }
                "translation" => Target::Translation(*joints.get(&node)?),
                "weights" => {
                    let mesh = &doc["meshes"][index(&doc["nodes"][node]["mesh"])];
                    let name = mesh["name"].as_str()?;
                    let mut keys = Vec::new();
                    for (column, field) in
                        mesh["extras"]["targetNames"].as_array()?.iter().enumerate()
                    {
                        let key = field.as_str()?;
                        let iris = match owners.get(key) {
                            Some((source, i)) if source == name => Some(*i),
                            None if !name.starts_with("Iris | ") => None,
                            _ => continue,
                        };
                        // Skin and garment panels, or lids and lashes, share
                        // one rig signal. Keep its original column in the row.
                        if signals.insert(key) {
                            keys.push(Weight {
                                column,
                                key: key.to_owned(),
                                iris,
                            });
                        }
                    }
                    Target::Weights(keys)
                }
                _ => return None,
            };
            let times = data(index(&sampler["input"]));
            duration = duration.max(*times.last()?);
            if !matches!(&target, Target::Weights(keys) if keys.is_empty()) {
                tracks.push(Track {
                    times,
                    values,
                    target,
                });
            }
        }
        (duration > 0. && !tracks.is_empty()).then_some(Self {
            duration: f64::from(duration),
            tracks,
            baked_hair,
        })
    }

    pub(super) fn apply(&self, rig: &mut Rig, seconds: f64, motion: &Motion, face: &Face) {
        let time = seconds.rem_euclid(self.duration) as f32;
        rig.reset();
        for track in &self.tracks {
            let (a, b, t) = track.sample(time);
            match &track.target {
                Target::Rotation(i) => {
                    let start = Quat::from_slice(a).normalize();
                    let end = Quat::from_slice(b).normalize();
                    let q = if t == 0. {
                        start
                    } else if t == 1. {
                        end
                    } else {
                        start.slerp(end, t)
                    };
                    rig.set_rotation(*i, q);
                }
                Target::Translation(i) => {
                    rig.set_translation(*i, Vec3::from_slice(a).lerp(Vec3::from_slice(b), t));
                }
                Target::Weights(keys) => {
                    for w in keys {
                        let j = w.column;
                        let value = a[j] * (1. - t) + b[j] * t;
                        rig.weight(&w.key, value.clamp(0., 1.) * w.gain(motion, face));
                    }
                }
            }
        }
        // New clips record absolute helper rotations, including static
        // strands. Controller-only recordings still need the live solver.
        if self.baked_hair {
            rig.update_baked();
        } else {
            rig.update();
        }
    }
}

impl Track {
    fn sample(&self, time: f32) -> (&[f32], &[f32], f32) {
        let last = self.times.len() - 1;
        let hi = self.times.partition_point(|&v| v < time).min(last);
        let lo = hi.saturating_sub(1);
        let t = if lo == hi {
            0.
        } else {
            ((time - self.times[lo]) / (self.times[hi] - self.times[lo])).clamp(0., 1.)
        };
        let width = self.values.len() / self.times.len();
        let row = |i: usize| &self.values[i * width..(i + 1) * width];
        (row(lo), row(hi), t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use serde_json::json;

    fn document() -> Value {
        // The glTF node numbers deliberately differ from skin joint indices.
        json!({
            "nodes": [
                {"name":"hips","children":[1],"translation":[0,0.9,0],"rotation":[0,0,1,0]},
                {"name":"hand.L","translation":[0,1,0]},
                {"name":"root","children":[0]},
                {"mesh":0}, {"mesh":1}, {"mesh":2}, {"mesh":3}
            ],
            "skins":[{"joints":[1,2,0]}],
            "meshes":[
                {"name":"Face","extras":{"targetNames":["Blink.L","Joy.L","Cheer.L"]}},
                {"name":"Lashes","extras":{"targetNames":["Blink.L","Joy.L","Cheer.L","Smile"]}},
                {"name":"Body","extras":{"targetNames":["TorsoDown","ThighUp.L","BellyUp"]}},
                {"name":"Iris | Lagoon.L","extras":{"targetNames":["Jelly.L","Stretch.L"]}}
            ],
            "animations":[{"name":"Other"},{
                "name":NAME,
                "samplers":[
                    {"input":0,"output":1,"interpolation":"LINEAR"},
                    {"input":0,"output":2},
                    {"input":3,"output":4},
                    {"input":3,"output":5},
                    {"input":3,"output":6},
                    {"input":3,"output":7}
                ],
                "channels":[
                    {"sampler":0,"target":{"node":0,"path":"rotation"}},
                    {"sampler":1,"target":{"node":0,"path":"translation"}},
                    {"sampler":2,"target":{"node":3,"path":"weights"}},
                    {"sampler":3,"target":{"node":4,"path":"weights"}},
                    {"sampler":4,"target":{"node":5,"path":"weights"}},
                    {"sampler":5,"target":{"node":6,"path":"weights"}}
                ]
            }]
        })
    }

    fn read(doc: &Value) -> Option<Greeting> {
        let owners = ["Jelly.L", "Stretch.L"]
            .map(|k| (k.to_owned(), ("Iris | Lagoon.L".to_owned(), 0_usize)));
        let h = std::f32::consts::FRAC_1_SQRT_2;
        // The middle quaternion uses the opposite sign. Its shortest path
        // from the identity is a quarter turn, exactly as with a positive q.
        Greeting::read(doc, &HashMap::from(owners), |id| match id {
            0 => vec![0., 6., 12.],
            1 => vec![0., 0., 0., 1., 0., 0., -h, -h, 0., 0., 0., 1.],
            2 => vec![0., 0.9, 0., 0.2, 1.1, 0., 0., 0.9, 0.],
            3 => vec![0., 3., 12.],
            4 => vec![0., 0., 0., 0.8, 0.6, 0.3, 0., 0., 0.],
            5 => vec![0., 0., 0., 0., 0.8, 0.6, 0.3, 0.7, 0., 0., 0., 0.],
            6 => vec![0., 0., 0., 0.5, 0.2, 0.4, 0., 0., 0.],
            7 => vec![0., 0., 0.97, 0., 0., 0.],
            _ => unreachable!(),
        })
    }

    #[test]
    fn shorter_tracks_hold_endpoints_while_the_rest_of_the_clip_continues() {
        let mut track = Track {
            times: Arc::from([1., 3., 9.]),
            values: Arc::from([0., 0.25, 1.]),
            target: Target::Weights(Vec::new()),
        };
        let sample = |track: &Track, time| {
            let (a, b, t) = track.sample(time);
            a[0] * (1. - t) + b[0] * t
        };
        assert_eq!(sample(&track, 0.), 0.);
        assert_eq!(sample(&track, 6.), 0.625);
        assert_eq!(sample(&track, 11.), 1.);
        track.times = Arc::from([6.]);
        track.values = Arc::from([0.75]);
        assert_eq!(sample(&track, 1.), 0.75);
        assert_eq!(sample(&track, 11.), 0.75);
    }

    #[test]
    fn optional_and_linear_only() {
        let mut doc = document();
        doc["animations"][1]["samplers"][0]["interpolation"] = json!("STEP");
        assert!(read(&doc).is_none());
        doc["animations"][1]["samplers"][0]["interpolation"] = json!("LINEAR");
        doc["animations"][1]["name"] = json!("AOI | 06 Katze");
        assert!(read(&doc).is_none());
        doc["animations"] = Value::Null;
        assert!(read(&doc).is_none());
    }

    #[test]
    fn recorded_strands_do_not_receive_controller_motion_twice() {
        let mut doc = document();
        let nodes = doc["nodes"].as_array_mut().unwrap();
        nodes[2]["children"] = json!([0, 7, 8]);
        nodes.push(json!({"name":"fringe.01.R"}));
        nodes.push(json!({"name":"strand","extras":{"hairFlow":[[7,0.5]]}}));
        doc["skins"][0]["joints"] = json!([1, 2, 0, 8, 7]);
        let mut rig = Rig::new(&doc, std::iter::repeat(Mat4::IDENTITY)).unwrap();
        let rotate = |node: usize| json!({"sampler":0,"target":{"node":node,"path":"rotation"}});
        doc["animations"][1]["channels"]
            .as_array_mut()
            .unwrap()
            .push(rotate(7));
        let live = read(&doc).unwrap();
        doc["animations"][1]["channels"]
            .as_array_mut()
            .unwrap()
            .push(rotate(8));
        let recorded = read(&doc).unwrap();
        let motion = Motion::default();
        let face = Face::default();
        let half = (Vec3::X + Vec3::Y).normalize();
        for (clip, expected) in [(&live, half), (&recorded, Vec3::Y), (&live, half)] {
            clip.apply(&mut rig, 6., &motion, &face);
            let actual = rig.matrices[3].transform_vector3(Vec3::X);
            assert!(actual.distance(expected) < 1e-5);
        }
    }

    #[test]
    fn absolute_pose_shortest_rotation_shared_signals_and_seam() {
        let doc = document();
        let mut rig = Rig::new(&doc, std::iter::repeat(Mat4::IDENTITY)).unwrap();
        let clip = read(&doc).unwrap();
        let mut motion = Motion::default();
        let mut face = Face::default();
        rig.lift(0.5);
        rig.tilt("hips", 25., 0., 0.);
        rig.weight("Frown", 1.);
        clip.apply(&mut rig, 3., &motion, &face);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        assert!(rig.line(0).0.distance(Vec3::new(0.1 - h, 1. + h, 0.)) < 1e-4);
        for (key, value) in [
            ("Frown", 0.),
            ("Blink.L", 0.8),
            ("Joy.L", 0.6),
            ("Cheer.L", 0.3),
            ("Smile", 0.7),
            ("Jelly.L", 0.97),
        ] {
            assert!((rig.weights[key] - value).abs() < 1e-6);
        }
        let pose = rig.matrices.clone();
        motion.level("Brust", 3.);
        motion.level("Oberschenkel", 0.);
        motion.level("Bauch", 2.);
        face.strengths[0] = 0.485;
        clip.apply(&mut rig, 15., &motion, &face);
        assert_eq!(rig.matrices, pose);
        assert_eq!(rig.weights["TorsoDown"], 1.5);
        assert_eq!(rig.weights["ThighUp.L"], 0.);
        assert_eq!(rig.weights["BellyUp"], 0.8);
        assert!((rig.weights["Jelly.L"] - 0.485).abs() < 1e-6);
        clip.apply(&mut rig, 1.5, &motion, &face);
        assert_eq!(rig.weights["Smile"], 0.35);
        clip.apply(&mut rig, 12., &motion, &face);
        assert_eq!(rig.weights["Joy.L"], 0.);
        assert!(rig.line(0).0.distance(Vec3::new(0., 1.9, 0.)) < 1e-5);
        rig.reset();
        rig.update();
        assert!(rig.line(0).0.distance(Vec3::new(0., -0.1, 0.)) < 1e-5);
    }
}
