//! Listening clips for the evidence page: the real mixer driven through short scenes (a
//! conversation over the village music, walking into the tavern in the rain, the music
//! moving through the day into a fight). Uses fetched recordings where present.
//!
//! `ENGINE_AUDIO_CLIPS=<dir> cargo test -p engine_audio --lib render_wave2_clips -- --ignored`

use std::path::PathBuf;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use engine_core::math::{DVec3, Vec3};

use crate::ambience::RainSound;
use crate::babble::{Babble, VoiceProfile};
use crate::crowd::CrowdSound;
use crate::mixer::{Command, Ducking, Mixer, MixerEvent, Play, Spatial};
use crate::stream::{OggStream, Resampled};
use crate::{Bus, Clock, Sound, VoiceId, dsp::db};

const FS: f32 = 48_000.0;

struct Scene {
    mixer: Mixer,
    tx: Sender<Command>,
    events: Receiver<MixerEvent>,
    out: Vec<f32>,
    next: u32,
    /// Every 50 ms: seconds, music and voice bus RMS (dBFS), how far the mix is ducked.
    levels: String,
}

impl Scene {
    fn new() -> Self {
        let (tx, rx) = unbounded();
        let (etx, events) = unbounded();
        let s = Self {
            mixer: Mixer::new(FS, rx, etx),
            tx,
            events,
            out: Vec::new(),
            next: 1,
            levels: "t,music_db,voice_db,duck\n".into(),
        };
        s.cmd(Command::SetBus {
            bus: Bus::Music,
            gain: db(-6.0),
            lowpass_hz: 22_000.0,
        });
        s.cmd(Command::Ducking(Ducking::default()));
        s.cmd(Command::SetReverb {
            room: 0.3,
            damping: 0.6,
            wet: 0.06,
        });
        s
    }

    fn cmd(&self, c: Command) {
        self.tx.send(c).unwrap();
    }

    #[allow(clippy::too_many_arguments)]
    fn play(
        &mut self,
        sound: Box<dyn Sound>,
        bus: Bus,
        gain_db: f32,
        at: Option<(DVec3, f32, f32)>,
        reverb: f32,
        outdoor: bool,
        fade_in: f32,
        pitch: f32,
    ) -> VoiceId {
        let id = VoiceId(self.next);
        self.next += 1;
        self.cmd(Command::Play(Box::new(Play {
            id,
            sound,
            bus,
            gain: db(gain_db),
            pitch,
            clock: Clock::Real(1.0),
            spatial: at.map(|(p, r, m)| Spatial {
                ref_distance: r,
                max_distance: m,
                delay: false,
                ..Spatial::at(p)
            }),
            reverb_send: reverb,
            start_at: None,
            delay_secs: 0.0,
            fade_in,
            outdoor,
        })));
        id
    }

    fn run(&mut self, secs: f32) {
        let mut buf = vec![0.0; (secs * FS) as usize * 2];
        for chunk in buf.chunks_mut((0.025 * FS) as usize * 2) {
            self.mixer.process(chunk, 2);
            while let Ok(e) = self.events.try_recv() {
                if let MixerEvent::Meters(m) = e {
                    let t = self.mixer.clock() as f32 / FS;
                    self.levels += &format!(
                        "{t:.3},{:.1},{:.1},{:.3}\n",
                        crate::dsp::to_db(m.bus_rms[Bus::Music.index()]).max(-90.0),
                        crate::dsp::to_db(m.bus_rms[Bus::Voice.index()]).max(-90.0),
                        m.duck
                    );
                }
            }
        }
        self.out.extend_from_slice(&buf);
    }

    fn listener(&self, p: DVec3) {
        self.cmd(Command::SetListener {
            position: p,
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::NEG_Z,
            velocity: Vec3::ZERO,
        });
    }
}

fn fetched(path: &str) -> Option<Arc<[u8]>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
    std::fs::read(root.join(path)).ok().map(Arc::from)
}

/// A fetched recording at the mixer's rate (its pitch), or nothing.
fn track(path: &str, start: f32) -> Option<(Box<dyn Sound>, f32)> {
    let s = OggStream::new(fetched(path)?).ok()?.starting_at(start);
    let pitch = s.sample_rate() as f32 / FS;
    Some((Box::new(s), pitch))
}

fn say(text: &str, who: VoiceProfile, mood: &str) -> (Box<dyn Sound>, f32) {
    let b = Babble::new(FS, text, who, mood, 0);
    let secs = b.secs();
    (Box::new(b), secs)
}

fn farmer() -> VoiceProfile {
    VoiceProfile {
        pitch_hz: 98.0,
        formant: 0.96,
        breath: 0.14,
        rate: 0.88,
        range: 0.85,
        rough: 0.35,
    }
}

fn woman() -> VoiceProfile {
    VoiceProfile {
        pitch_hz: 205.0,
        formant: 1.17,
        breath: 0.2,
        rate: 1.02,
        range: 1.15,
        rough: 0.05,
    }
}

/// The village music, and a conversation over it: the music ducks under each line and comes
/// back after. With `voices` false, the music alone (the engine before this round).
fn conversation(voices: bool) -> Scene {
    let mut s = Scene::new();
    s.listener(DVec3::ZERO);
    if let Some((m, pitch)) = track("audio/music/village/zhelanov_new_sword.ogg", 20.0) {
        s.play(m, Bus::Music, -4.0, None, 0.0, false, 2.0, pitch);
    }
    // A breeze and birds' worth of outdoor bed so the ambience ducking shows too.
    let mut wind = crate::ambience::WindSound::new(FS, 4);
    wind.set_param("speed", 3.0);
    s.play(
        Box::new(wind),
        Bus::Ambience,
        -8.0,
        None,
        0.0,
        true,
        1.0,
        1.0,
    );
    s.run(3.5);
    let lines = [
        (
            farmer(),
            "",
            "You came up the valley road? Not many do, this time of year.",
        ),
        (
            woman(),
            "",
            "I did. The bridge at the ford is out, so I walked the long way.",
        ),
        (
            farmer(),
            "",
            "Then you'll want feeding. Board's on the rail. Mind the dog.",
        ),
        (woman(), "happy", "Thank you! I won't stay past morning."),
    ];
    let spots = [DVec3::new(-0.8, 1.6, -1.8), DVec3::new(0.9, 1.6, -1.6)];
    for (i, (who, mood, text)) in lines.iter().enumerate() {
        let (b, secs) = say(text, *who, mood);
        if voices {
            s.play(
                b,
                Bus::Voice,
                -3.0,
                Some((spots[i % 2], 1.5, 45.0)),
                0.15,
                false,
                0.0,
                1.0,
            );
        }
        s.run(secs + 0.45);
    }
    s.run(4.0);
    s
}

/// Standing in the rain outside the tavern, the door opening, walking in: the band and the
/// crowd through a shut door, then the open door, then the room's reverb around you and the
/// rain dull on the other side of the walls.
fn tavern() -> Scene {
    let mut s = Scene::new();
    let center = DVec3::new(0.0, 1.5, -8.0);
    s.listener(DVec3::new(0.0, 1.6, 6.0));
    let mut rain = RainSound::new(FS, 11);
    rain.set_param("intensity", 6.0);
    rain.set_param("hard", 0.6);
    rain.set_param("soft", 0.4);
    s.play(
        Box::new(rain),
        Bus::Ambience,
        -2.0,
        None,
        0.0,
        true,
        1.0,
        1.0,
    );
    let band = track("audio/music/tavern/kyster_saltarello_197115.ogg", 30.0);
    let band_id = band.map(|(m, pitch)| {
        s.play(
            m,
            Bus::World,
            -3.0,
            Some((center, 5.0, 45.0)),
            0.45,
            false,
            0.0,
            pitch,
        )
    });
    let bed: Option<Box<dyn Sound>> = fetched("audio/ambience/crowd/bonnyorbit_334140.ogg")
        .and_then(|b| OggStream::new(b).ok())
        .map(|o| {
            let rate = o.sample_rate() as f32;
            Box::new(Resampled::new(
                o.looping(0.0, 0.0).starting_at(10.0),
                rate,
                FS,
            )) as Box<dyn Sound>
        });
    let mut crowd = CrowdSound::new(FS, 5, bed, None);
    crowd.set_param("people", 18.0);
    let crowd_id = s.play(
        Box::new(crowd),
        Bus::World,
        0.0,
        Some((center, 6.0, 46.0)),
        0.25,
        false,
        1.0,
        1.0,
    );
    let mut ids = vec![crowd_id];
    ids.extend(band_id);
    // Outside, the door shut: through the planks.
    for id in &ids {
        s.cmd(Command::SetOcclusion {
            id: *id,
            amount: 0.92,
        });
    }
    s.run(6.0);
    // The door swings open.
    for id in &ids {
        s.cmd(Command::SetOcclusion {
            id: *id,
            amount: 0.3,
        });
    }
    s.run(5.0);
    // Through the door and in: the room's reverb, the rain behind the walls.
    for k in 0..20 {
        let z = 6.0 - k as f64 * 0.5;
        s.listener(DVec3::new(0.0, 1.6, z));
        if k == 10 {
            for id in &ids {
                s.cmd(Command::SetOcclusion {
                    id: *id,
                    amount: 0.0,
                });
            }
            let (room, damping, wet) = crate::rooms::reverb_for_rt60(0.7);
            s.cmd(Command::SetReverb { room, damping, wet });
            s.cmd(Command::SetIndoors { amount: 0.35 });
        }
        s.run(0.2);
    }
    s.cmd(Command::SetIndoors { amount: 0.88 });
    s.run(9.0);
    s
}

/// The music through a day: dawn, a crossfade into the village, a fight cutting in, its
/// end fading out into silence.
fn moods() -> Scene {
    let mut s = Scene::new();
    s.listener(DVec3::ZERO);
    let play = |s: &mut Scene, path: &str, start: f32, fade: f32| {
        track(path, start)
            .map(|(m, pitch)| s.play(m, Bus::Music, -3.0, None, 0.0, false, fade, pitch))
    };
    let dawn = play(&mut s, "audio/music/dawn/theojt_510948.ogg", 0.0, 3.0);
    s.run(12.0);
    if let Some(id) = dawn {
        s.cmd(Command::Stop { id, fade: 6.0 });
    }
    let village = play(
        &mut s,
        "audio/music/village/zhelanov_new_sword.ogg",
        0.0,
        4.0,
    );
    s.run(12.0);
    if let Some(id) = village {
        s.cmd(Command::Stop { id, fade: 1.0 });
    }
    let fight = play(&mut s, "audio/music/fight/eastman_battle.ogg", 4.6, 0.6);
    s.run(14.0);
    if let Some(id) = fight {
        s.cmd(Command::Stop { id, fade: 4.0 });
    }
    s.run(6.0);
    s
}

#[test]
#[ignore]
fn render_wave2_clips() {
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    for (name, x) in [
        ("conversation_before", conversation(false)),
        ("conversation_after", conversation(true)),
        ("tavern_in_the_rain", tavern()),
        ("music_through_the_day", moods()),
    ] {
        std::fs::write(dir.join(format!("{name}.levels.csv")), &x.levels).unwrap();
        let x = x.out;
        let path = dir.join(format!("{name}.wav"));
        crate::save_wav(&path, &x, FS).unwrap();
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!(
            "{} {:.1} s, peak {:.1} dB",
            path.display(),
            x.len() as f32 / 2.0 / FS,
            crate::dsp::to_db(peak)
        );
    }
}

#[test]
#[ignore]
fn fetched_music_decodes_and_loops() {
    for p in [
        "audio/music/fight/eastman_battle.ogg",
        "audio/music/night/awrmacd_387223.ogg",
    ] {
        let Some(b) = fetched(p) else { continue };
        let len = OggStream::duration(&b);
        let mut s = OggStream::new(b).unwrap().looping(1.0, 0.0);
        let ch = s.channels();
        let rate = s.sample_rate() as f32;
        let mut buf = vec![0.0; 4096 * ch];
        let mut total = 0usize;
        while (total as f32) < (len + 5.0) * rate {
            let n = s.fill(&mut buf);
            assert_eq!(n, 4096, "{p} keeps looping");
            assert!(buf.iter().all(|v| v.is_finite()));
            total += n;
        }
        println!("{p}: {len:.1} s, looped past its end");
    }
}
