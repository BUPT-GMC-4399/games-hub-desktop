//! 20 ms mono frames, mixed into stereo at the listener.
use anyhow::{Context, Result, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use tokio::sync::mpsc;

pub struct Session {
    _streams: [cpal::Stream; 2],
    sender: tokio::task::AbortHandle,
}
impl Session {
    pub fn join(room: Arc<crate::room::Room>, channel: String) -> Result<Self> {
        let (tx, mut rx) = mpsc::channel(4);
        let streams = room.audio.open(tx)?;
        room.send(crate::room::Command::Voice(Some(channel)))?;
        let task = tokio::spawn(async move {
            while let Some(frame) = rx.recv().await {
                room.route_voice(room.id, &frame);
            }
        });
        Ok(Self {
            _streams: streams,
            sender: task.abort_handle(),
        })
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.sender.abort();
    }
}

const RATE: u32 = 16000;
const SAMPLES: usize = 320;
pub const FRAME: usize = 12 + 2 * SAMPLES;
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    #[serde(default)]
    pub yaw: f32,
}

impl Pose {
    pub fn valid(&self) -> bool {
        [self.x, self.y, self.z, self.yaw]
            .iter()
            .all(|v| v.is_finite() && v.abs() < 1e6)
    }
    fn gains(&self, src: Pose) -> (f32, f32) {
        let (x, y, z) = (src.x - self.x, src.y - self.y, src.z - self.z);
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let dist = (x * x + y * y + z * z).sqrt();
        let pan = ((x * cos - z * sin) / dist.max(1.)).clamp(-1., 1.);
        let gain = 1. / (1. + (dist / 6.).powi(2));
        (
            ((1. - pan) * 0.5).sqrt() * gain,
            ((1. + pan) * 0.5).sqrt() * gain,
        )
    }
}

#[derive(Default)]
pub struct Audio {
    pub pose: RwLock<Pose>,
    pub flat: AtomicBool,
    pub muted: AtomicBool,
    pub deaf: AtomicBool,
    pub error: Mutex<Option<String>>,
    tracks: Mutex<BTreeMap<u32, VecDeque<[f32; 2]>>>,
}

impl Audio {
    pub fn incoming(&self, id: u32, b: &[u8]) {
        if b.len() != FRAME || self.deaf.load(Relaxed) {
            return;
        }
        let mut f = b[..12]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|n| f32::from_le_bytes(*n));
        let Some(((x, y), z)) = f.next().zip(f.next()).zip(f.next()) else {
            return;
        };
        let src = Pose { x, y, z, yaw: 0. };
        if !src.valid() {
            return;
        }
        let (l, r) = if self.flat.load(Relaxed) {
            (0.7, 0.7)
        } else {
            self.pose.read().gains(src)
        };
        let mut tracks = self.tracks.lock();
        if tracks.len() >= 32 && !tracks.contains_key(&id) {
            return;
        }
        let q = tracks.entry(id).or_default();
        while q.len() > 5 * SAMPLES {
            q.drain(..SAMPLES);
        }
        q.extend(b[12..].as_chunks::<2>().0.iter().map(|s| {
            let sample = i16::from_le_bytes(*s) as f32 / 32768.;
            [l * sample, r * sample]
        }));
    }

    #[cfg(test)]
    pub fn has_audio(&self, id: u32) -> bool {
        self.tracks.lock().contains_key(&id)
    }
    #[cfg(test)]
    pub fn first_stereo_sample(&self, id: u32) -> Option<[f32; 2]> {
        self.tracks.lock().get(&id)?.front().copied()
    }
    pub fn clear(&self) {
        self.tracks.lock().clear();
    }

    pub fn open(self: &Arc<Self>, tx: mpsc::Sender<Vec<u8>>) -> Result<[cpal::Stream; 2]> {
        let host = cpal::default_host();
        let mic = host.default_input_device().context("未找到麦克风")?;
        let speaker = host.default_output_device().context("未找到扬声器")?;
        let input = mic.default_input_config()?;
        let output = speaker.default_output_config()?;
        ensure!(
            [&input, &output]
                .iter()
                .all(|s| s.sample_format() == cpal::SampleFormat::F32),
            "请选用支持浮点混音的 Windows 默认设备"
        );
        let (ir, or) = (input.sample_rate(), output.sample_rate());
        let (ic, oc) = (input.channels() as usize, output.channels() as usize);
        let on_error =
            |a: Arc<Audio>| move |e: cpal::StreamError| *a.error.lock() = Some(e.to_string());
        let mut packet = Vec::with_capacity(FRAME);
        let mut phase = 0;
        let a = self.clone();
        let capture = mic.build_input_stream(
            &input.config(),
            move |data: &[f32], _| {
                if a.muted.load(Relaxed) || a.deaf.load(Relaxed) {
                    packet.clear();
                    return;
                }
                for frame in data.chunks_exact(ic) {
                    phase += RATE;
                    while phase >= ir {
                        phase -= ir;
                        if packet.is_empty() {
                            let p = *a.pose.read();
                            for v in [p.x, p.y, p.z] {
                                packet.extend_from_slice(&v.to_le_bytes());
                            }
                        }
                        let sample = (frame.iter().sum::<f32>() / ic as f32 * 32767.) as i16;
                        packet.extend_from_slice(&sample.to_le_bytes());
                        if packet.len() == FRAME {
                            let _ = tx.try_send(packet.clone());
                            packet.clear();
                        }
                    }
                }
            },
            on_error(self.clone()),
            None,
        )?;
        let a = self.clone();
        let mut phase = 0;
        let playback = speaker.build_output_stream(
            &output.config(),
            move |data: &mut [f32], _| {
                data.fill(0.);
                let Some(mut tracks) = a.tracks.try_lock() else {
                    return;
                };
                if a.deaf.load(Relaxed) {
                    tracks.clear();
                    return;
                }
                for frame in data.chunks_exact_mut(oc) {
                    let (mut l, mut r) = (0f32, 0f32);
                    for s in tracks.values().filter_map(|q| q.front()) {
                        l += s[0];
                        r += s[1];
                    }
                    if oc == 1 {
                        frame[0] = ((l + r) * 0.5).clamp(-1., 1.);
                    } else {
                        frame[0] = l.clamp(-1., 1.);
                        frame[1] = r.clamp(-1., 1.);
                    }
                    phase += RATE;
                    while phase >= or {
                        phase -= or;
                        for q in tracks.values_mut() {
                            q.pop_front();
                        }
                    }
                }
                tracks.retain(|_, q| !q.is_empty());
            },
            on_error(self.clone()),
            None,
        )?;
        self.clear();
        playback.play()?;
        capture.play()?;
        Ok([capture, playback])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distance_yaw_and_malformed_audio() {
        let mut listener = Pose::default();
        let mut other = Pose {
            x: 2.,
            ..Default::default()
        };
        let (l, r) = listener.gains(other);
        assert!(l < r);
        listener.yaw = 180.;
        assert!(listener.gains(other).0 > 0.8);
        other.x = 40.;
        assert!(listener.gains(other).0 < 0.05);
        let a = Audio::default();
        a.incoming(1, &[0; 9]);
        a.incoming(2, &[255; FRAME]);
        assert!(a.tracks.lock().is_empty());
        for _ in 0..30 {
            a.incoming(1, &[0; FRAME]);
        }
        assert!(a.tracks.lock()[&1].len() <= 6 * SAMPLES);
    }
}
