//! Listening clips for the evidence page: the real mixer driven through short scenes (a
//! conversation over the village music, walking into the tavern in the rain, the music
//! moving through the day into a fight). Uses fetched recordings where present.
//!
//! `ENGINE_AUDIO_CLIPS=<dir> cargo test -p engine_audio --lib render_wave2_clips -- --ignored`

use std::path::PathBuf;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use engine_core::math::{DVec3, Vec3};
use engine_world::DamageKind;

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

#[test]
#[ignore]
fn calibrate_layers() {
    use crate::ambience::{CollapseSound, FireSound};
    use crate::mill::{Waterwheel, WaterwheelSound};
    let rms = |s: &mut dyn Sound, from: f32, to: f32| {
        let ch = s.channels();
        let mut buf = vec![0.0; (to * FS) as usize * ch];
        let n = s.fill(&mut buf);
        let a = (from * FS) as usize * ch;
        let x = &buf[a..(n * ch).max(a)];
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    };
    for size in [2.0, 10.0, 40.0, 150.0, 300.0, 600.0] {
        let mut f = FireSound::new(FS, 3);
        f.set_param("size", size);
        println!(
            "fire {size}: {:.4} level {:.3}",
            rms(&mut f, 3.0, 8.0),
            FireSound::level(size)
        );
    }
    for fuel in [150.0, 400.0, 1500.0] {
        let mut c = CollapseSound::new(FS, fuel, 3);
        let crash = c.crash_secs();
        let mut buf = vec![0.0; (crash as f64 * FS as f64) as usize + (FS * 6.0) as usize];
        c.fill(&mut buf);
        let seg = |a: f32, b: f32| {
            let x = &buf[(a * FS) as usize..(b * FS) as usize];
            (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
        };
        println!(
            "collapse {fuel}: crash at {crash:.2} strain {:.4} crash {:.4} tail {:.4}",
            seg(0.0, crash),
            seg(crash, crash + 0.5),
            seg(crash + 0.5, crash + 4.0)
        );
    }
    for mm in [1.0, 6.0, 20.0] {
        let mut r = RainSound::new(FS, 3);
        r.set_param("intensity", mm);
        r.set_param("hard", 0.5);
        r.set_param("soft", 0.5);
        println!("rain {mm}: {:.4}", rms(&mut r, 3.0, 6.0));
    }
    for rpm in [6.0, 12.0, 20.0] {
        let w = Waterwheel {
            rpm: Some(rpm),
            ..Default::default()
        };
        let mut s = WaterwheelSound::new(FS, &w, 3);
        s.set_param("rpm", rpm);
        println!("wheel {rpm}: {:.4} wet {}", rms(&mut s, 2.0, 8.0), w.wet);
    }
    let mut r = crate::recordings::Recordings::with_root(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    );
    for p in [
        "fetched/audio/ambience/fire/craigsmith_large_fire_483318.ogg",
        "fetched/audio/ambience/fire/craigsmith_collapse_487142.ogg",
        "fetched/audio/ambience/fire/craigsmith_creak_483355.ogg",
        "fetched/audio/ambience/mill/benniknop_weir_351359.ogg",
        "fetched/audio/ambience/mill/tombinambur_waterwheel_344180.ogg",
    ] {
        let t = std::time::Instant::now();
        let x = r.wait(p, 30.0).unwrap();
        println!(
            "{p}: rms {:.4} ({:.1} dB) {:.1}s {}Hz {}ch in {:?}",
            x.rms,
            crate::dsp::to_db(x.rms),
            x.secs,
            x.rate,
            x.channels,
            t.elapsed()
        );
    }
}

/// The asset folder's recordings, for the clips.
fn recordings() -> crate::recordings::Recordings {
    crate::recordings::Recordings::with_root(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    )
}

/// Standing in the rain, then stepping into a cottage and shutting the door; `roof` adds the
/// roof drumming overhead (and, once the door opens again, the water off the eaves).
fn rain_indoors(roof: bool) -> Scene {
    use crate::roof::{RoofKind, RoofRainSound, RunoffSound};
    let mut s = Scene::new();
    s.listener(DVec3::new(0.0, 1.6, 6.0));
    let mut rain = RainSound::new(FS, 11);
    rain.set_param("intensity", 8.0);
    rain.set_param("soft", 0.6);
    rain.set_param("hard", 0.4);
    let rain = s.play(
        Box::new(rain),
        Bus::Ambience,
        0.0,
        None,
        0.0,
        true,
        1.0,
        1.0,
    );
    s.run(6.0);
    // In through the door, which shuts behind you.
    let (room, damping, wet) = crate::rooms::reverb_for_rt60(0.5);
    s.cmd(Command::SetReverb { room, damping, wet });
    s.cmd(Command::SetIndoors { amount: 0.88 });
    s.listener(DVec3::new(0.0, 1.6, -1.0));
    if !roof {
        // Before: under a roof the rain only changed what it fell on.
        s.cmd(Command::SetParam {
            id: rain,
            name: "soft",
            value: 0.0,
        });
        s.cmd(Command::SetParam {
            id: rain,
            name: "hard",
            value: 1.0,
        });
        s.cmd(Command::SetParam {
            id: rain,
            name: "intensity",
            value: 4.8,
        });
        s.run(14.0);
        return s;
    }
    let mut drum = RoofRainSound::new(FS, RoofKind::Wood, 5);
    drum.set_param("intensity", 8.0);
    drum.set_param("height", 2.4);
    s.play(
        Box::new(drum),
        Bus::Ambience,
        0.0,
        None,
        0.0,
        false,
        1.0,
        1.0,
    );
    s.run(8.0);
    // The door opens: the rain comes in, and the water pouring off the eaves outside it.
    s.cmd(Command::SetIndoors { amount: 0.4 });
    let mut runoff = RunoffSound::new(FS, 9);
    runoff.set_param("flow", 8.0);
    let at = DVec3::new(0.6, 0.05, 3.6);
    let id = s.play(
        Box::new(runoff),
        Bus::Ambience,
        0.0,
        Some((at, 1.0, 30.0)),
        0.2,
        false,
        1.0,
        1.0,
    );
    s.cmd(Command::SetOcclusion { id, amount: 0.3 });
    s.run(6.0);
    s
}

/// The same rain on four roofs, five seconds each: thatch, planks, tiles, tin.
fn roofs() -> Scene {
    use crate::roof::{RoofKind, RoofRainSound};
    let mut s = Scene::new();
    s.listener(DVec3::ZERO);
    let (room, damping, wet) = crate::rooms::reverb_for_rt60(0.5);
    s.cmd(Command::SetReverb { room, damping, wet });
    s.cmd(Command::SetIndoors { amount: 0.88 });
    let mut rain = RainSound::new(FS, 11);
    rain.set_param("intensity", 8.0);
    rain.set_param("soft", 0.6);
    rain.set_param("hard", 0.4);
    s.play(
        Box::new(rain),
        Bus::Ambience,
        0.0,
        None,
        0.0,
        true,
        0.5,
        1.0,
    );
    let mut prev = None;
    for (i, kind) in RoofKind::ALL.into_iter().enumerate() {
        let mut drum = RoofRainSound::new(FS, kind, 5 + i as u64);
        drum.set_param("intensity", 8.0);
        drum.set_param("height", 2.4);
        if let Some(id) = prev {
            s.cmd(Command::Stop { id, fade: 0.3 });
        }
        prev = Some(s.play(
            Box::new(drum),
            Bus::Ambience,
            0.0,
            None,
            0.0,
            false,
            0.3,
            1.0,
        ));
        s.run(5.0);
    }
    s
}

#[test]
#[ignore]
fn render_roof_and_layer_clips() {
    use crate::fires::{COLLAPSE_DEBRIS, FIRE_BED, TIMBER_CREAK, collapse_sound, fire_sound};
    use crate::mill::{WEIR, WHEEL, Waterwheel, wheel_sound};
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut rec = recordings();
    let mut get = |p: &str| rec.wait(p, 30.0);
    let (fire, debris, creak, weir, wheel) = (
        get(FIRE_BED),
        get(COLLAPSE_DEBRIS),
        get(TIMBER_CREAK),
        get(WEIR),
        get(WHEEL),
    );
    assert!(fire.is_some(), "run fetch-assets audio first");
    let alone = |mut s: Box<dyn Sound>, secs: f32| {
        let ch = s.channels();
        let mut buf = vec![0.0; (secs * FS) as usize * ch];
        let n = s.fill(&mut buf);
        buf.truncate(n * ch);
        if ch == 1 {
            buf.iter().flat_map(|v| [*v, *v]).collect::<Vec<f32>>()
        } else {
            buf
        }
    };
    let w = Waterwheel {
        rpm: Some(12.0),
        ..Default::default()
    };
    let clips: Vec<(&str, Vec<f32>)> = vec![
        ("rain_indoors_before", rain_indoors(false).out),
        ("rain_indoors_after", rain_indoors(true).out),
        ("roofs", roofs().out),
        (
            "fire_300m2_layered",
            alone(
                fire_sound(FS, 300.0, 21, fire.as_ref(), Default::default()),
                20.0,
            ),
        ),
        (
            "collapse_400kg_layered",
            alone(
                collapse_sound(FS, 400.0, 5, debris.as_ref(), creak.as_ref()),
                10.0,
            ),
        ),
        (
            "waterwheel_12rpm_layered",
            alone(
                wheel_sound(FS, &w, 12.0, 8, weir.as_ref(), wheel.as_ref()),
                20.0,
            ),
        ),
    ];
    for (name, x) in clips {
        let path = dir.join(format!("{name}.wav"));
        crate::save_wav(&path, &x, FS).unwrap();
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
        println!(
            "{} {:.1} s, rms {:.1} dB, peak {:.1} dB",
            path.display(),
            x.len() as f32 / 2.0 / FS,
            crate::dsp::to_db(rms),
            crate::dsp::to_db(peak)
        );
    }
}

/// Every animal call in turn, half a second apart, and a raid on the fold: the evidence for
/// the animal voices.
#[test]
#[ignore]
fn render_animal_clips() {
    use crate::animal::AnimalCallSound;
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut out: Vec<f32> = Vec::new();
    for (i, (species, call, urgency)) in [
        ("wolf", "howl", 0.0),
        ("wolf", "growl", 0.5),
        ("dog", "bark", 0.3),
        ("dog", "bark", 1.0),
        ("dog", "yelp", 0.5),
        ("dog", "whine", 0.0),
        ("sheep", "bleat", 0.0),
        ("sheep", "bleat", 0.9),
        ("deer", "bark", 0.5),
        ("deer", "snort", 0.3),
        ("boar", "grunt", 0.0),
        ("boar", "squeal", 0.8),
        ("horse", "whinny", 0.2),
        ("bear", "huff", 0.5),
        ("bear", "jaw_pop", 0.8),
        ("bear", "growl", 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = AnimalCallSound::new(FS, species, call, urgency, 1.0, 40 + i as u64);
        let mut buf = vec![0.0; (s.secs() * FS) as usize + 10];
        let n = s.fill(&mut buf);
        buf.truncate(n);
        out.extend(buf.iter().flat_map(|v| [*v, *v]));
        out.extend(std::iter::repeat_n(0.0, (0.5 * FS) as usize * 2));
        println!("{species} {call} {urgency}: {:.2} s", n as f32 / FS);
    }
    crate::save_wav(&dir.join("animal_calls.wav"), &out, FS).unwrap();
    let raid = raid().out;
    crate::save_wav(&dir.join("raid_on_the_fold.wav"), &raid, FS).unwrap();
}

/// The calls that have recordings, synthesized (before) and recorded (after), each twice,
/// at the level the game plays them: the evidence for the recorded calls.
#[test]
#[ignore]
fn render_recorded_calls() {
    use crate::animal::{AnimalCallSound, sounding_rms};
    use crate::animal_takes::{TakeSound, cuts_for};
    use crate::recordings::Recording;
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
    let (mut before, mut after) = (Vec::<f32>::new(), Vec::<f32>::new());
    let gap = |out: &mut Vec<f32>, secs: f32| {
        out.extend(std::iter::repeat_n(0.0, (secs * FS) as usize * 2));
    };
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
    let dbfs = |x: f32| 20.0 * x.max(1e-9).log10();
    for (species, call) in [
        ("wolf", "howl"),
        ("dog", "bark"),
        ("sheep", "bleat"),
        ("deer", "bellow"),
    ] {
        let level = sounding_rms(FS, species, call);
        let cuts = cuts_for(species, call);
        for k in 0..2 {
            let mut s = AnimalCallSound::new(FS, species, call, 0.3, 1.0, 90 + k);
            let mut buf = vec![0.0; (s.secs() * FS) as usize + 10];
            let n = s.fill(&mut buf);
            buf.truncate(n);
            before.extend(buf.iter().flat_map(|v| [*v, *v]));
            gap(&mut before, 0.6);
            // Cuts from different files where there are several.
            let (file, cut) = cuts[(k as usize * cuts.len() / 2 + 1) % cuts.len()];
            let bytes: Arc<[u8]> = std::fs::read(root.join(&file.file))
                .expect("fetched recording (cargo run -p fetch-assets -- audio)")
                .into();
            let rec = Recording::from_bytes(bytes).unwrap();
            let mut t =
                TakeSound::filtered(FS, &rec, cut, 1.0, level / cut.rms, file.highpass_hz).unwrap();
            let mut buf = vec![0.0; (t.secs(FS) * FS) as usize + 10];
            let n = t.fill(&mut buf);
            buf.truncate(n);
            println!(
                "{species} {call}: synth {:.1} dB, {} @{:.1}s {:.1} dB",
                dbfs(level),
                file.file,
                cut.start,
                dbfs(rms(&buf))
            );
            after.extend(buf.iter().flat_map(|v| [*v, *v]));
            gap(&mut after, 0.6);
        }
    }
    crate::save_wav(&dir.join("animals_recorded_before.wav"), &before, FS).unwrap();
    crate::save_wav(&dir.join("animals_recorded_after.wav"), &after, FS).unwrap();
}

/// Night at the sheepfold: wolves howl far off, the flock murmurs; then they come. The dog
/// raises the alarm, the wolves growl at the fence, the sheep panic, a wolf yelps.
fn raid() -> Scene {
    use crate::animal::AnimalCallSound;
    let mut s = Scene::new();
    s.listener(DVec3::new(0.0, 1.6, 0.0));
    let mut seed = 100u64;
    let mut call = |s: &mut Scene, species: &str, c: &str, urgency: f32, at: DVec3| {
        seed += 1;
        let sound = AnimalCallSound::new(FS, species, c, urgency, 1.0, seed);
        let range = sound.shape().range_m;
        s.play(
            Box::new(sound),
            Bus::World,
            0.0,
            Some((at, 1.0, range)),
            0.3,
            false,
            0.0,
            1.0,
        );
    };
    let sheep = [
        DVec3::new(-4.0, 0.6, 6.0),
        DVec3::new(3.0, 0.6, 8.0),
        DVec3::new(6.0, 0.6, 4.0),
        DVec3::new(-2.0, 0.6, 10.0),
    ];
    // Calm: far howls, a sheep or two.
    call(&mut s, "wolf", "howl", 0.0, DVec3::new(-380.0, 20.0, 600.0));
    s.run(2.0);
    call(&mut s, "sheep", "bleat", 0.0, sheep[0]);
    s.run(2.5);
    call(&mut s, "wolf", "howl", 0.0, DVec3::new(-300.0, 20.0, 520.0));
    s.run(1.5);
    call(&mut s, "sheep", "bleat", 0.0, sheep[2]);
    s.run(3.0);
    // They come: the dog's alarm.
    call(&mut s, "dog", "bark", 0.6, DVec3::new(2.0, 0.5, 2.0));
    s.run(1.5);
    call(&mut s, "wolf", "growl", 0.7, DVec3::new(-9.0, 0.7, 14.0));
    call(&mut s, "sheep", "bleat", 0.9, sheep[1]);
    s.run(1.0);
    call(&mut s, "dog", "bark", 1.0, DVec3::new(0.0, 0.5, 6.0));
    call(&mut s, "sheep", "bleat", 0.9, sheep[3]);
    s.run(1.2);
    call(&mut s, "wolf", "growl", 0.9, DVec3::new(-6.0, 0.7, 11.0));
    call(&mut s, "sheep", "bleat", 1.0, sheep[0]);
    s.run(1.5);
    call(&mut s, "dog", "bark", 1.0, DVec3::new(-3.0, 0.5, 9.0));
    s.run(1.0);
    call(&mut s, "wolf", "yelp", 0.8, DVec3::new(-7.0, 0.7, 13.0));
    call(&mut s, "sheep", "bleat", 0.8, sheep[2]);
    s.run(2.0);
    call(&mut s, "dog", "bark", 0.5, DVec3::new(-5.0, 0.5, 14.0));
    s.run(4.0);
    s
}

/// Melee, before and after the combat round: a catalogue of blows (each with its swing) and
/// a sword-and-shield fighter in mail against an axeman in a gambeson.
/// Wolves biting the Valley hand (shirt, bare arm, a mail sleeve) and a boar goring: before,
/// an animal's bite played as a sword's cut; now jaws and tusks, most bites with a snarl.
#[test]
#[ignore]
fn render_bite_clips() {
    use crate::animal::AnimalCallSound;
    use crate::combat::{Blow, MeleeHitSound, Striker, Struck};
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mono = |s: &mut dyn Sound, secs: f32| {
        let mut buf = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut buf);
        buf.truncate(n);
        buf
    };
    let struck = [Struck::Cloth, Struck::Flesh, Struck::Mail, Struck::Cloth];
    for after in [false, true] {
        let mut out: Vec<f32> = Vec::new();
        for (i, sk) in struck.into_iter().enumerate() {
            let seed = 700 + i as u64;
            let st = match (after, i) {
                (false, _) => Striker::Blade,
                (true, 3) => Striker::Tusk,
                (true, _) => Striker::Bite,
            };
            let blow = Blow::new(st, sk, 0.6).kind(DamageKind::Slash).clean(0.6);
            let mut buf = mono(&mut MeleeHitSound::new(FS, blow, seed), 1.2);
            if after && st == Striker::Bite && i != 1 {
                let snarl = mono(
                    &mut crate::combat::Clipped::new(
                        AnimalCallSound::new(FS, "wolf", "snarl", 0.8, 1.0, seed),
                        FS,
                        0.7,
                        0.15,
                    ),
                    2.0,
                );
                buf.resize(buf.len().max(snarl.len()), 0.0);
                for (k, v) in snarl.iter().enumerate() {
                    buf[k] += v;
                }
            }
            out.extend(buf.iter().flat_map(|v| [*v, *v]));
            out.extend(std::iter::repeat_n(0.0, (0.7 * FS) as usize * 2));
        }
        let name = if after {
            "bites_after.wav"
        } else {
            "bites_before.wav"
        };
        crate::save_wav(&dir.join(name), &out, FS).unwrap();
    }
}

#[test]
#[ignore]
fn render_combat_clips() {
    use crate::combat::{Blow, GearSound, MeleeHitSound, Striker, Struck, SwingSound};
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mono = |s: &mut dyn Sound, secs: f32| {
        let mut buf = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut buf);
        buf.truncate(n);
        buf
    };
    let mut out: Vec<f32> = Vec::new();
    let list = [
        (Striker::Blade, Struck::Flesh, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Cloth, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Padded, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Mail, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Plate, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Shield, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Steel, 1.0, DamageKind::Slash),
        (Striker::Dagger, Struck::Flesh, 0.8, DamageKind::Pierce),
        (Striker::Spear, Struck::Mail, 1.2, DamageKind::Pierce),
        (Striker::Axe, Struck::Shield, 1.3, DamageKind::Slash),
        (Striker::GreatAxe, Struck::Padded, 1.6, DamageKind::Slash),
        (Striker::Mace, Struck::Plate, 1.3, DamageKind::Blunt),
        (Striker::Mace, Struck::Mail, 1.3, DamageKind::Blunt),
        (Striker::Mace, Struck::Flesh, 1.5, DamageKind::Blunt),
        (Striker::Fist, Struck::Flesh, 0.8, DamageKind::Blunt),
        (Striker::Blade, Struck::Wood, 1.0, DamageKind::Slash),
        (Striker::Blade, Struck::Stone, 1.0, DamageKind::Slash),
    ];
    for (i, (st, sk, strength, kind)) in list.into_iter().enumerate() {
        let seed = 500 + i as u64;
        let mut swing = mono(&mut SwingSound::new(FS, st, 0.35, strength, seed), 1.0);
        let hit_at = (0.2 * FS) as usize;
        let blow = Blow::new(st, sk, strength).kind(kind).clean(0.7);
        let hit = mono(&mut MeleeHitSound::new(FS, blow, seed), 3.0);
        swing.resize(swing.len().max(hit_at + hit.len()), 0.0);
        for (k, v) in hit.iter().enumerate() {
            swing[hit_at + k] += v;
        }
        let peak = swing.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!(
            "{} on {}: {:.2} s, peak {:.1} dBFS",
            st.name(),
            sk.name(),
            swing.len() as f32 / FS,
            crate::dsp::to_db(peak)
        );
        out.extend(swing.iter().flat_map(|v| [*v, *v]));
        out.extend(std::iter::repeat_n(0.0, (0.6 * FS) as usize * 2));
    }
    // Walking in mail with a sword at the hip: gear on each step.
    for k in 0..8 {
        let g = mono(&mut GearSound::new(FS, 0.9, true, 1.0, 900 + k), 1.0);
        let mut step = vec![0.0; (0.55 * FS) as usize];
        for (j, v) in g.iter().enumerate().take(step.len()) {
            step[j] = *v;
        }
        out.extend(step.iter().flat_map(|v| [*v, *v]));
    }
    crate::save_wav(&dir.join("combat_blows.wav"), &out, FS).unwrap();
    crate::save_wav(&dir.join("duel_before.wav"), &duel(false).out, FS).unwrap();
    crate::save_wav(&dir.join("duel_after.wav"), &duel(true).out, FS).unwrap();
}

/// A sword-and-shield fighter in mail (left) against an axeman in a gambeson (right), three
/// meters off. Before: the swings' whoosh only, as `AttackEvent` gave it, and silent blows.
fn duel(after: bool) -> Scene {
    use crate::combat::{Blow, MeleeHitSound, Striker, Struck, SwingSound};
    use crate::effects::WhooshSound;
    let mut s = Scene::new();
    s.listener(DVec3::new(0.0, 1.6, 0.0));
    let left = DVec3::new(-0.8, 1.3, -3.0);
    let right = DVec3::new(0.8, 1.3, -3.2);
    let mid = (left + right) * 0.5;
    // (start s, swinger on the left, striker, struck, strength, kind, clean)
    let exchanges = [
        (
            0.3,
            true,
            Striker::Blade,
            Struck::Steel,
            1.0,
            DamageKind::Slash,
            0.4,
        ),
        (
            1.3,
            false,
            Striker::Axe,
            Struck::Shield,
            1.2,
            DamageKind::Slash,
            0.7,
        ),
        (
            2.3,
            true,
            Striker::Blade,
            Struck::Padded,
            1.0,
            DamageKind::Slash,
            0.7,
        ),
        (
            3.2,
            false,
            Striker::Axe,
            Struck::Mail,
            1.2,
            DamageKind::Slash,
            0.6,
        ),
        (
            4.2,
            true,
            Striker::Blade,
            Struck::Flesh,
            1.1,
            DamageKind::Slash,
            0.9,
        ),
        (
            5.0,
            false,
            Striker::Axe,
            Struck::Shield,
            1.4,
            DamageKind::Slash,
            0.5,
        ),
        (
            5.9,
            true,
            Striker::Blade,
            Struck::Padded,
            1.0,
            DamageKind::Pierce,
            0.8,
        ),
        (
            6.9,
            false,
            Striker::Axe,
            Struck::Steel,
            1.3,
            DamageKind::Slash,
            0.3,
        ),
        (
            7.8,
            true,
            Striker::Blade,
            Struck::Flesh,
            1.6,
            DamageKind::Slash,
            0.95,
        ),
    ];
    let mut t = 0.0;
    for (i, (at, from_left, st, sk, strength, kind, clean)) in exchanges.into_iter().enumerate() {
        s.run(at - t);
        t = at;
        let seed = 700 + i as u64;
        let swinger = if from_left { left } else { right };
        let target = if from_left { right } else { left };
        let swing: Box<dyn Sound> = if after {
            Box::new(SwingSound::new(FS, st, 0.35, strength, seed))
        } else {
            Box::new(WhooshSound::new(FS, 0.33, 1.0, seed))
        };
        s.play(
            swing,
            Bus::World,
            0.0,
            Some((swinger, 1.5, 40.0)),
            0.2,
            false,
            0.0,
            1.0,
        );
        s.run(0.2);
        t += 0.2;
        if after {
            let blow = Blow::new(st, sk, strength).kind(kind).clean(clean);
            let at = if matches!(sk, Struck::Steel | Struck::Shield) {
                mid
            } else {
                target
            };
            s.play(
                Box::new(MeleeHitSound::new(FS, blow, seed)),
                Bus::World,
                0.0,
                Some((at, 2.0, 120.0)),
                0.35,
                false,
                0.0,
                1.0,
            );
        }
    }
    s.run(2.0);
    s
}

/// Wind on the road, before and after the woods round: a walk from open meadow past a beech
/// wood on the left into spruce, an 8 m/s wind with gusts, a storm gust at the end.
#[test]
#[ignore]
fn render_woods_clips() {
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    crate::save_wav(&dir.join("road_wind_before.wav"), &road_walk(false).out, FS).unwrap();
    crate::save_wav(&dir.join("road_wind_after.wav"), &road_walk(true).out, FS).unwrap();
    // Each kind alone at 4, 8 and 12 m/s: leaves, bare branches, conifers, grass.
    let mut out: Vec<f32> = Vec::new();
    use crate::woods::{FoliageWindSound, Stand};
    for (b, c, g, l) in [
        (1.0, 0.0, 0.0, 1.0),
        (1.0, 0.0, 0.0, 0.0),
        (0.0, 1.0, 0.0, 1.0),
        (0.0, 0.0, 1.0, 1.0),
    ] {
        for v in [4.0, 8.0, 12.0] {
            let stand = Stand {
                wind: v,
                broadleaf: b,
                conifer: c,
                grass: g,
                leaves: l,
            };
            let mut s = FoliageWindSound::new(FS, stand, 3);
            let mut buf = vec![0.0; (2.5 * FS) as usize];
            s.fill(&mut buf);
            // Four sides' worth, as the bed plays it.
            out.extend(buf.iter().flat_map(|v| [*v * 2.0, *v * 2.0]));
        }
        out.extend(std::iter::repeat_n(0.0, (0.5 * FS) as usize * 2));
    }
    crate::save_wav(&dir.join("woods_kinds.wav"), &out, FS).unwrap();
}

fn road_walk(after: bool) -> Scene {
    use crate::ambience::WindSound;
    use crate::woods::{CreakSound, FoliageWindSound, Stand};
    let mut s = Scene::new();
    s.listener(DVec3::new(0.0, 1.6, 0.0));
    let wind = s.play(
        Box::new(WindSound::new(FS, 9)),
        Bus::Ambience,
        0.0,
        None,
        0.0,
        true,
        1.0,
        1.0,
    );
    // North, east, south, west, 18 m out in the crowns.
    let at = [
        DVec3::new(0.0, 9.6, -18.0),
        DVec3::new(18.0, 9.6, 0.0),
        DVec3::new(0.0, 9.6, 18.0),
        DVec3::new(-18.0, 9.6, 0.0),
    ];
    let mut sides = Vec::new();
    if after {
        for (i, p) in at.iter().enumerate() {
            let id = s.play(
                Box::new(FoliageWindSound::new(FS, Stand::default(), 30 + i as u64)),
                Bus::Ambience,
                0.0,
                Some((*p, 18.0, 200.0)),
                0.0,
                false,
                1.0,
                1.0,
            );
            sides.push(id);
        }
    }
    // (seconds, wind at the crowns, per side: broadleaf, conifer, grass)
    type Sides = [(f32, f32, f32); 4];
    let legs: [(f32, f32, Sides); 5] = [
        // Open meadow.
        (6.0, 7.0, [(0.0, 0.0, 1.0); 4]),
        // A beech wood on the left (west), meadow on the right.
        (
            6.0,
            8.0,
            [
                (0.3, 0.0, 0.6),
                (0.0, 0.0, 1.0),
                (0.3, 0.0, 0.6),
                (0.9, 0.0, 0.1),
            ],
        ),
        // Into mixed wood.
        (5.0, 8.0, [(0.6, 0.3, 0.0); 4]),
        // Spruce.
        (6.0, 9.0, [(0.05, 0.85, 0.0); 4]),
        // A storm gust through the spruce.
        (5.0, 13.0, [(0.05, 0.85, 0.0); 4]),
    ];
    let mut seed = 50;
    for (secs, v, stands) in legs {
        s.cmd(Command::SetParam {
            id: wind,
            name: "speed",
            value: v * 0.6,
        });
        for (id, (b, c, g)) in sides.iter().zip(stands) {
            for (name, value) in [
                ("wind", v),
                ("broadleaf", b),
                ("conifer", c),
                ("grass", g),
                ("leaves", 1.0),
            ] {
                s.cmd(Command::SetParam {
                    id: *id,
                    name,
                    value,
                });
            }
        }
        let creaky = after && stands[0].1 > 0.5;
        let mut t = 0.0;
        while t < secs {
            let step = 1.0f32.min(secs - t);
            if creaky && (seed % 4 == 0 || (v > 12.0 && seed % 2 == 0)) {
                let p = DVec3::new(((seed * 7) % 30) as f64 - 15.0, 8.0, -12.0);
                s.play(
                    Box::new(CreakSound::new(FS, ((v - 7.0) / 8.0).clamp(0.2, 1.2), seed)),
                    Bus::Ambience,
                    0.0,
                    Some((p, 6.0, 120.0)),
                    0.1,
                    false,
                    0.0,
                    1.0,
                );
            }
            seed += 1;
            s.run(step);
            t += step;
        }
    }
    s
}

/// Rain under the trees, before and after: a shower over a meadow, then under a beech wood,
/// then the shower passes and the wood goes on dripping.
#[test]
#[ignore]
fn render_canopy_rain_clips() {
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    crate::save_wav(&dir.join("wood_rain_before.wav"), &wood_rain(false).out, FS).unwrap();
    crate::save_wav(&dir.join("wood_rain_after.wav"), &wood_rain(true).out, FS).unwrap();
}

fn wood_rain(after: bool) -> Scene {
    use crate::woods::{CanopyRainSound, interception};
    let mut s = Scene::new();
    s.listener(DVec3::new(0.0, 1.6, 0.0));
    let rain = s.play(
        Box::new(RainSound::new(FS, 21)),
        Bus::Ambience,
        0.0,
        None,
        0.0,
        true,
        1.0,
        1.0,
    );
    let canopy = after.then(|| {
        s.play(
            Box::new(CanopyRainSound::new(FS, 22)),
            Bus::Ambience,
            0.0,
            None,
            0.0,
            true,
            1.0,
            1.0,
        )
    });
    let set = |s: &mut Scene, id: VoiceId, name: &'static str, value: f32| {
        s.cmd(Command::SetParam { id, name, value });
    };
    // (seconds, mm/h, beech overhead, water in the crowns)
    for (secs, mm, beech, wet) in [
        (6.0, 4.0, 0.0, 0.0),
        (8.0, 4.0, 0.9, 1.0),
        (8.0, 0.0, 0.9, 0.8),
    ] {
        let caught = if after { interception(beech, 0.0) } else { 0.0 };
        set(&mut s, rain, "intensity", mm * (1.0 - caught));
        set(&mut s, rain, "soft", 1.0);
        if let Some(id) = canopy {
            set(&mut s, id, "intensity", mm);
            set(&mut s, id, "broadleaf", beech);
            set(&mut s, id, "wet", wet);
        }
        s.run(secs);
    }
    s
}

/// The tavern's hearth from a table 2.5 m away, 45 s: synthesized only, and with the fetched
/// fireplace recording under it.
#[test]
#[ignore]
fn render_hearth_clips() {
    use crate::hearths::{HEARTH_BED, HearthSound, bed_rms};
    use crate::layers::{Layer, Layered};
    use crate::recordings::Recordings;
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut recs =
        Recordings::with_root(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
    let size = 0.35;
    let mut render = |name: &str, bed: Option<&str>| {
        let hearth = HearthSound::new(FS, size, true, 21);
        let mut s: Box<dyn Sound> = match bed.and_then(|b| recs.wait(b, 10.0)) {
            Some(rec) => {
                let stream = rec.open(FS, 3.0, Some(0.0)).unwrap();
                Box::new(
                    Layered::new(hearth, FS)
                        .with(Layer::new(stream).gain(rec.gain_for(bed_rms(size)))),
                )
            }
            None if bed.is_some() => return,
            None => Box::new(hearth),
        };
        let mut buf = vec![0.0; (45.0 * FS) as usize];
        for c in buf.chunks_mut(1024) {
            s.fill(c);
        }
        let out: Vec<f32> = buf.iter().flat_map(|v| [v / 2.5, v / 2.5]).collect();
        let rms = (out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32).sqrt();
        println!("{name}: {:.1} dBFS", 20.0 * rms.max(1e-9).log10());
        crate::save_wav(&dir.join(name), &out, FS).unwrap();
    };
    render("hearth_synth.wav", None);
    render("hearth.wav", Some(HEARTH_BED));
}

/// Six birds' alarm calls (rook, raven, mallard, gull, heron, red grouse), as they played
/// synthesized and now (recorded where the bird has cuts).
#[test]
#[ignore]
fn render_bird_clips() {
    render_calls(
        "birds",
        &[
            ("rook", "caw"),
            ("raven", "kronk"),
            ("mallard", "quack"),
            ("gull", "kek"),
            ("heron", "croak"),
            ("grouse", "go_back"),
        ],
    );
}

/// The wild beasts' calls (`npc::wildlife`) and the horses', 20 m off: synthesized before, as
/// the game plays them now after. `ENGINE_AUDIO_CLIPS` names the folder.
#[test]
#[ignore]
fn render_beast_clips() {
    render_calls(
        "beasts",
        &[
            ("horse", "whinny"),
            ("horse", "nicker"),
            ("horse", "snort"),
            ("boar", "grunt"),
            ("boar", "squeal"),
            ("bear", "growl"),
            ("bear", "huff"),
            ("fox", "bark"),
            ("fox", "scream"),
        ],
    );
}

/// `name`_before.wav (every call synthesized) and `name`_after.wav (a recorded cut where the
/// animal has them, as the game plays it, else the synthesis), each call 20 m off.
fn render_calls(name: &str, calls: &[(&str, &str)]) {
    use crate::animal::AnimalCallSound;
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
    for after in [false, true] {
        let mut out: Vec<f32> = Vec::new();
        for (i, &(species, call)) in calls.iter().enumerate() {
            let cuts = crate::animal_takes::cuts_for(species, call);
            let take = (after && !cuts.is_empty()).then(|| {
                let (file, cut) = cuts[(i * 5 + 1) % cuts.len()];
                let bytes: Arc<[u8]> = std::fs::read(root.join(&file.file))
                    .expect("fetched recording (cargo run -p fetch-assets -- audio)")
                    .into();
                let rec = crate::recordings::Recording::from_bytes(bytes).unwrap();
                let level = crate::animal::sounding_rms(FS, species, call);
                crate::animal_takes::TakeSound::filtered(
                    FS,
                    &rec,
                    cut,
                    1.0,
                    level / cut.rms,
                    file.highpass_hz,
                )
                .unwrap()
            });
            let mut s: Box<dyn Sound> = match take {
                Some(t) => Box::new(t),
                None => Box::new(AnimalCallSound::new(
                    FS,
                    species,
                    call,
                    0.6,
                    1.0,
                    900 + i as u64,
                )),
            };
            let mut buf = vec![0.0; (6.0 * FS) as usize];
            let n = s.fill(&mut buf);
            buf.truncate(n);
            // 20 m off.
            out.extend(buf.iter().flat_map(|v| [v * 0.15, v * 0.15]));
            out.extend(std::iter::repeat_n(0.0, (1.0 * FS) as usize * 2));
        }
        let when = if after { "after" } else { "before" };
        crate::save_wav(&dir.join(format!("{name}_{when}.wav")), &out, FS).unwrap();
    }
}

/// A sandstorm's wall coming over you in a 14 m/s wind (`sand.rs`): the wind alone before;
/// after, the sand's grains rising as the dust thickens, the storm's roar in its body and the
/// wall's dense head, then the body behind it. `ENGINE_AUDIO_CLIPS` names the folder.
#[test]
#[ignore]
fn render_sandstorm_clips() {
    use crate::ambience::{WindSound, WindTakes};
    use crate::hail::Bed;
    use crate::sand::{SAND_GRAIN_BEDS, SAND_ROAR_BEDS, grain_level, roar_level, upwind_dust};
    let dir = PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut recordings = crate::recordings::Recordings::with_root(root);
    let secs = 26.0;
    let wind = 14.0;
    // Dust at the ears: clear, the wall's foot, its head, the body behind.
    let dust = |t: f32| -> f32 {
        let s = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0.0, 1.0);
        let up = s(4.0, 11.0) * 1.0 + s(11.0, 14.0) * 0.85 - s(18.0, 22.0) * 0.85;
        up.max(0.0)
    };
    for after in [false, true] {
        let mut w = WindSound::new(FS, 7).with_takes(WindTakes::gather(&mut recordings, true), 7);
        w.set_param("speed", wind);
        w.set_param("wind", wind);
        let mut beds: Vec<(Bed, bool)> = Vec::new();
        if after {
            for (b, roar) in [(&SAND_GRAIN_BEDS[0], false), (&SAND_ROAR_BEDS[0], true)] {
                let rec = recordings
                    .wait(b.path, 10.0)
                    .expect("fetched sand (cargo run -p fetch-assets -- audio)");
                beds.push((Bed::new(&rec, b.from, b.to, b.rms, FS, 3).unwrap(), roar));
            }
        }
        let block = (0.05 * FS) as usize;
        let n = (secs * FS) as usize / block;
        let mut out: Vec<f32> = Vec::with_capacity(n * block * 2);
        let mut buf = vec![0.0; block * 2];
        for i in 0..n {
            let t = i as f32 * 0.05;
            let mut mix = vec![0.0; block * 2];
            buf.fill(0.0);
            w.fill(&mut buf);
            for (m, v) in mix.iter_mut().zip(&buf) {
                *m += v;
            }
            for (bed, roar) in beds.iter_mut() {
                // The wall comes on at 20 m/s: what is `d` m upwind now is here `d / 20` s on.
                let coming = upwind_dust(Vec3::new(-wind, 0.0, 0.0), |d| dust(t + d / 20.0));
                let level = if *roar {
                    roar_level(dust(t).max(coming), wind, 0.0)
                } else {
                    grain_level(dust(t), wind, 0.0)
                };
                bed.set_param("level", level);
                buf.fill(0.0);
                bed.fill(&mut buf);
                for (m, v) in mix.iter_mut().zip(&buf) {
                    *m += v;
                }
            }
            out.extend(mix);
        }
        let name = if after {
            "sandstorm_after.wav"
        } else {
            "sandstorm_before.wav"
        };
        crate::save_wav(&dir.join(name), &out, FS).unwrap();
    }
}
