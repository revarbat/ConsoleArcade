//! Retro sound effects made in code, played with rodio (feature "sound", on by default).
//! With no sound device, or a build without the feature, loud effects ring the terminal bell.
#![cfg_attr(not(feature = "sound"), allow(dead_code))] // the bell-only build never makes samples
use std::f32::consts::TAU;

/// Every sound any game can make. Pick the closest one; add new ones here (and to ALL and synth).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Laser,  // player shot
    Boom,   // enemy explodes
    Die,    // player explodes
    Bomb,   // big blast
    Rescue, // happy rising notes
    Splat,  // falling pitch, something lost
    Grab,   // alarm warble
    Step1,  // four low marching beats
    Step2,
    Step3,
    Step4,
    Thrust, // short engine hiss
    Pump,   // short rising blip
    Pop,    // small burst
    Warp,   // long rising sweep (level done)
    Dive,   // falling whistle (enemy attacks)
    Start,  // game start jingle
    Hit,    // short low blip (hit but not destroyed)
    Hum,    // 0.3 s of a warbling hum; play it again every 9 frames for a steady drone
}

pub const ALL: [Sfx; 19] = [
    Sfx::Laser, Sfx::Boom, Sfx::Die, Sfx::Bomb, Sfx::Rescue, Sfx::Splat, Sfx::Grab, Sfx::Step1, Sfx::Step2,
    Sfx::Step3, Sfx::Step4, Sfx::Thrust, Sfx::Pump, Sfx::Pop, Sfx::Warp, Sfx::Dive, Sfx::Start, Sfx::Hit,
    Sfx::Hum,
];

impl Sfx {
    /// Worth a terminal bell when there is no real sound. Frequent small sounds are not.
    fn loud(self) -> bool {
        matches!(self, Sfx::Boom | Sfx::Die | Sfx::Bomb | Sfx::Rescue | Sfx::Splat | Sfx::Grab | Sfx::Warp | Sfx::Start)
    }
}

/// Makes a sound effect: mono samples in -1..=1 at `rate` Hz.
pub fn synth(s: Sfx, rate: f32) -> Vec<f32> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    // pitch slides from f0 to f1 Hz and fades out; square wave for that arcade buzz
    let tone = |f0: f32, f1: f32, secs: f32, square: bool| -> Vec<f32> {
        let n = (secs * rate) as usize;
        let mut ph = 0.0f32;
        (0..n).map(|i| {
            let t = i as f32 / n as f32;
            ph += (f0 + (f1 - f0) * t) / rate;
            let v = if square { if ph.fract() < 0.5 { 1.0 } else { -1.0 } } else { (ph * TAU).sin() };
            v * (1.0 - t)
        }).collect()
    };
    // filtered noise; smaller `smooth` = deeper rumble
    let mut boom = |secs: f32, smooth: f32| -> Vec<f32> {
        let n = (secs * rate) as usize;
        let mut lp = 0.0f32;
        (0..n).map(|i| {
            let t = i as f32 / n as f32;
            lp += (noise() - lp) * smooth;
            lp * (1.0 - t) * (1.0 - t)
        }).collect()
    };
    let notes = |fs: &[f32], each: f32| -> Vec<f32> { fs.iter().flat_map(|&f| tone(f, f, each, true)).collect() };
    let (v, vol): (Vec<f32>, f32) = match s {
        Sfx::Laser => (tone(1800.0, 300.0, 0.12, true), 0.12),
        Sfx::Boom => (boom(0.35, 0.5), 0.5),
        Sfx::Die => (boom(1.2, 0.12), 0.8),
        Sfx::Bomb => (boom(0.9, 0.06), 0.9),
        Sfx::Rescue => (notes(&[523.0, 659.0, 784.0, 1047.0], 0.07), 0.15),
        Sfx::Splat => (tone(600.0, 80.0, 0.3, false), 0.5),
        Sfx::Grab => (notes(&[900.0, 650.0, 900.0, 650.0, 900.0, 650.0], 0.05), 0.12),
        Sfx::Step1 => (tone(98.0, 90.0, 0.09, true), 0.3),
        Sfx::Step2 => (tone(92.0, 85.0, 0.09, true), 0.3),
        Sfx::Step3 => (tone(87.0, 80.0, 0.09, true), 0.3),
        Sfx::Step4 => (tone(82.0, 75.0, 0.09, true), 0.3),
        Sfx::Thrust => (boom(0.12, 0.3), 0.15),
        Sfx::Pump => (tone(150.0, 300.0, 0.08, true), 0.15),
        Sfx::Pop => (boom(0.15, 0.8), 0.5),
        Sfx::Warp => (tone(100.0, 2000.0, 0.8, true), 0.15),
        Sfx::Dive => (tone(1500.0, 400.0, 0.6, false), 0.3),
        Sfx::Start => (notes(&[784.0, 1047.0, 1319.0, 1568.0], 0.06), 0.15),
        Sfx::Hit => (tone(400.0, 200.0, 0.05, true), 0.15),
        Sfx::Hum => {
            // pitch wobbles 6 times a second; short fades at both ends so back-to-back copies don't click
            let n = (0.3 * rate) as usize;
            let mut ph = 0.0f32;
            ((0..n).map(|i| {
                let t = i as f32 / rate;
                ph += (520.0 + 120.0 * (TAU * 6.0 * t).sin()) / rate;
                let edge = (i.min(n - i) as f32 / (0.01 * rate)).min(1.0);
                (ph * TAU).sin().signum() * 0.5 * edge + (ph * TAU).sin() * 0.5 * edge
            }).collect(), 0.1)
        }
    };
    let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    v.into_iter().map(|x| x / peak * vol).collect()
}

/// Plays this frame's sounds, each once. Returns true when the caller should ring the bell instead.
pub fn play(audio: &Option<Audio>, sfx: &[Sfx]) -> bool {
    let mut bell = false;
    for (i, &s) in sfx.iter().enumerate() {
        if sfx[..i].contains(&s) { continue; }
        match audio {
            Some(a) => a.play(s),
            None => bell |= s.loud(),
        }
    }
    bell
}

#[cfg(feature = "sound")]
mod device {
    use super::{synth, Sfx, ALL};
    use rodio::{buffer::SamplesBuffer, cpal::BufferSize, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink};
    use std::num::NonZero;

    const RATE: u32 = 22_050;

    pub struct Audio { sink: MixerDeviceSink, sounds: Vec<SamplesBuffer> }

    /// rodio asks for 50 ms blocks. Some devices (AirPods with their microphone on) refuse: let those pick.
    fn own_size(_: DeviceSinkError) -> Result<MixerDeviceSink, DeviceSinkError> { DeviceSinkBuilder::from_default_device()?.with_buffer_size(BufferSize::Default).open_stream() }

    /// Works, or there is no sound device at all.
    #[cfg(test)]
    #[test]
    fn a_device_may_pick_its_own_block_size() {
        assert_eq!(own_size(DeviceSinkError::NoDevice).is_ok(), DeviceSinkBuilder::open_default_sink().or_else(own_size).is_ok());
    }

    impl Audio {
        /// None when there is no sound device, or NO_SOUND is set.
        pub fn new() -> Option<Audio> {
            if std::env::var_os("NO_SOUND").is_some_and(|v| !v.is_empty()) { return None; }
            let mut sink = DeviceSinkBuilder::open_default_sink().or_else(own_size).ok()?;
            sink.log_on_drop(false); // it would print over the game screen on quit
            let (one, rate) = (NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap());
            let sounds = ALL.iter().map(|&s| SamplesBuffer::new(one, rate, synth(s, RATE as f32))).collect();
            Some(Audio { sink, sounds })
        }

        pub fn play(&self, s: Sfx) { self.sink.mixer().add(self.sounds[s as usize].clone()); }

        /// Every sound turned into silence, so a test can play on the real device.
        #[cfg(test)]
        pub fn mute(&mut self) { self.sounds.fill(SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap(), vec![0.0; 99])); }
    }
}

/// Built with `--no-default-features` (e.g. Linux without ALSA dev files): terminal bell only.
#[cfg(not(feature = "sound"))]
mod device {
    pub struct Audio;
    impl Audio {
        pub fn new() -> Option<Audio> { None }
        pub fn play(&self, _: super::Sfx) {}
    }
}

pub use device::Audio;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_and_never_clips() {
        for s in ALL {
            let v = synth(s, 22_050.0);
            let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(v.len() > 1000 && peak > 0.05 && peak <= 1.0, "{:?}", s);
        }
        assert!(ALL.iter().enumerate().all(|(i, &s)| s as usize == i)); // play() indexes by variant
    }

    #[test]
    fn bell_only_for_loud_sounds_without_audio() {
        assert!(!play(&None, &[Sfx::Laser, Sfx::Laser]));
        assert!(play(&None, &[Sfx::Laser, Sfx::Boom]));
    }

    #[test]
    #[cfg(feature = "sound")]
    fn no_bell_when_there_is_a_sound_device() {
        let Some(mut a) = Audio::new() else { return }; // no device here, or NO_SOUND
        a.mute();
        assert!(!play(&Some(a), &ALL));
    }
}
