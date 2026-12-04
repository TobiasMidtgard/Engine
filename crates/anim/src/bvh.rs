//! Biovision Hierarchy (`.bvh`) motion capture: a joint hierarchy with offsets and rotation
//! channels, then one line of channel values per frame. Parsed as written (the file's own
//! units and axes); [`crate::mocap`] turns takes into clips on the engine's skeletons.

use engine_core::math::{Quat, Vec3};

/// One joint of the hierarchy (End Sites are joints with no channels, named `<parent>_end`).
#[derive(Debug, Clone, PartialEq)]
pub struct BvhJoint {
    pub name: String,
    pub parent: Option<usize>,
    /// From the parent joint, in the parent's frame (file units).
    pub offset: Vec3,
    /// The joint's channels in file order, and where they start in a frame's values.
    pub channels: Vec<Channel>,
    pub first: usize,
}

/// One channel of a joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Position(usize),
    Rotation(usize),
}

/// A parsed motion: the hierarchy and its frames.
#[derive(Debug, Clone, PartialEq)]
pub struct Bvh {
    pub joints: Vec<BvhJoint>,
    /// Seconds per frame.
    pub frame_time: f32,
    /// Channel values per frame (degrees for rotations).
    pub frames: Vec<Vec<f32>>,
}

/// Every joint's world position and rotation in one frame (file units and axes).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BvhPose {
    pub position: Vec<Vec3>,
    pub rotation: Vec<Quat>,
}

impl Bvh {
    /// Parse a `.bvh` file's text.
    pub fn parse(text: &str) -> Result<Bvh, String> {
        let mut words = text.split_whitespace().peekable();
        let mut joints: Vec<BvhJoint> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut current: Option<usize> = None;
        let mut channels = 0usize;
        let number = |w: Option<&str>| -> Result<f32, String> {
            w.ok_or("unexpected end of file")?
                .parse::<f32>()
                .map_err(|e| format!("bad number: {e}"))
        };
        loop {
            let Some(word) = words.next() else {
                return Err("no MOTION section".into());
            };
            match word {
                "HIERARCHY" => {}
                "ROOT" | "JOINT" | "End" => {
                    let name = words.next().ok_or("joint without a name")?;
                    let parent = stack.last().copied();
                    let name = if word == "End" {
                        let p = parent.ok_or("End Site at the top")?;
                        format!("{}_end", joints[p].name)
                    } else {
                        name.to_string()
                    };
                    joints.push(BvhJoint {
                        name,
                        parent,
                        offset: Vec3::ZERO,
                        channels: Vec::new(),
                        first: channels,
                    });
                    current = Some(joints.len() - 1);
                }
                "{" => stack.push(current.ok_or("brace without a joint")?),
                "}" => {
                    stack.pop();
                }
                "OFFSET" => {
                    let j = current.ok_or("OFFSET without a joint")?;
                    let x = number(words.next())?;
                    let y = number(words.next())?;
                    let z = number(words.next())?;
                    joints[j].offset = Vec3::new(x, y, z);
                }
                "CHANNELS" => {
                    let j = current.ok_or("CHANNELS without a joint")?;
                    let n = number(words.next())? as usize;
                    joints[j].first = channels;
                    for _ in 0..n {
                        let c = words.next().ok_or("missing channel")?;
                        let axis = match c.chars().next() {
                            Some('X') => 0,
                            Some('Y') => 1,
                            Some('Z') => 2,
                            _ => return Err(format!("unknown channel {c}")),
                        };
                        joints[j].channels.push(if c.ends_with("position") {
                            Channel::Position(axis)
                        } else {
                            Channel::Rotation(axis)
                        });
                    }
                    channels += n;
                }
                "MOTION" => break,
                other => return Err(format!("unexpected {other}")),
            }
        }
        // Frames: N
        let _ = words.next();
        let n = number(words.next())? as usize;
        // Frame Time: t
        let _ = words.next();
        let _ = words.next();
        let frame_time = number(words.next())?;
        let mut frames = Vec::with_capacity(n);
        for _ in 0..n {
            let mut f = Vec::with_capacity(channels);
            for _ in 0..channels {
                f.push(number(words.next())?);
            }
            frames.push(f);
        }
        if joints.is_empty() || frames.is_empty() {
            return Err("no joints or no frames".into());
        }
        Ok(Bvh {
            joints,
            frame_time,
            frames,
        })
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }

    /// Length in seconds.
    pub fn duration(&self) -> f32 {
        self.frames.len() as f32 * self.frame_time
    }

    /// Forward kinematics of frame `f` (clamped): world positions and rotations.
    pub fn pose(&self, f: usize) -> BvhPose {
        let values = &self.frames[f.min(self.frames.len() - 1)];
        let mut pose = BvhPose {
            position: Vec::with_capacity(self.joints.len()),
            rotation: Vec::with_capacity(self.joints.len()),
        };
        for j in &self.joints {
            let mut offset = j.offset;
            let mut r = Quat::IDENTITY;
            for (k, c) in j.channels.iter().enumerate() {
                let v = values.get(j.first + k).copied().unwrap_or(0.0);
                match *c {
                    // Root position channels place the joint (they replace the offset).
                    Channel::Position(axis) => offset[axis] = v,
                    Channel::Rotation(axis) => {
                        let a = v.to_radians();
                        r *= match axis {
                            0 => Quat::from_rotation_x(a),
                            1 => Quat::from_rotation_y(a),
                            _ => Quat::from_rotation_z(a),
                        };
                    }
                }
            }
            let (p, q) = match j.parent {
                Some(p) => (
                    pose.position[p] + pose.rotation[p] * offset,
                    pose.rotation[p] * r,
                ),
                None => (offset, r),
            };
            pose.position.push(p);
            pose.rotation.push(q.normalize());
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM: &str = "HIERARCHY
ROOT Hips
{
  OFFSET 0 0 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Yrotation Xrotation
  JOINT Arm
  {
    OFFSET 1 0 0
    CHANNELS 3 Zrotation Yrotation Xrotation
    End Site
    {
      OFFSET 2 0 0
    }
  }
}
MOTION
Frames: 2
Frame Time: .0083333
0 10 0 0 0 0 0 0 0
1 10 0 90 0 0 0 90 0
";

    #[test]
    fn joints_follow_their_channels() {
        let b = Bvh::parse(ARM).unwrap();
        assert_eq!(b.joints.len(), 3);
        assert_eq!(b.joints[2].name, "Arm_end");
        assert_eq!(b.frames.len(), 2);
        let p = b.pose(0);
        assert!((p.position[2] - Vec3::new(3.0, 10.0, 0.0)).length() < 1e-5);
        // The hips turn 90° about Z (the arm points up), the arm 90° about Y on top.
        let p = b.pose(1);
        assert!((p.position[1] - Vec3::new(1.0, 11.0, 0.0)).length() < 1e-5);
        let end = p.position[2] - p.position[1];
        let want = Quat::from_rotation_z(90f32.to_radians())
            * Quat::from_rotation_y(90f32.to_radians())
            * Vec3::new(2.0, 0.0, 0.0);
        assert!((end - want).length() < 1e-4, "{end} vs {want}");
        assert!((b.duration() - 2.0 * 0.0083333).abs() < 1e-6);
    }
}
