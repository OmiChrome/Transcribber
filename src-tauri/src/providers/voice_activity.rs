//! Speech or silence, per 20 ms frame of 16 kHz audio: the frame's energy against an adaptive noise
//! floor. Both routes listen for pauses with it: Codex cuts its requests there, Claude its streams.

use crate::audio::TARGET_RATE;

/// Samples per analysis frame (20 ms).
pub const FRAME: usize = (TARGET_RATE as usize) / 50;
pub const FRAME_MS: u32 = 20;
/// Frame RMS below this (about -44 dBFS) never counts as speech.
const MIN_THRESHOLD: f32 = 200.0;
/// The first frames (200 ms) only measure the room noise.
const CALIBRATION_FRAMES: u32 = 10;
/// Upper bound for the measured noise floor, in case the user was already speaking.
const MAX_CALIBRATED_FLOOR: f32 = 600.0;

/// Energy-based speech detector with an adaptive noise floor.
pub struct VoiceActivity {
    /// Sum of squares of the samples of the frame in progress.
    energy: f64,
    samples: usize,
    noise_floor: f32,
    calibration_frames: u32,
    calibration_sum: f32,
}

impl Default for VoiceActivity {
    fn default() -> Self {
        Self {
            energy: 0.0,
            samples: 0,
            noise_floor: 100.0,
            calibration_frames: 0,
            calibration_sum: 0.0,
        }
    }
}

impl VoiceActivity {
    /// Feeds one sample; when it completes a frame, returns whether that frame was speech.
    pub fn push(&mut self, sample: i16) -> Option<bool> {
        self.energy += f64::from(sample) * f64::from(sample);
        self.samples += 1;
        if self.samples < FRAME {
            return None;
        }
        let rms = (self.energy / self.samples as f64).sqrt() as f32;
        self.energy = 0.0;
        self.samples = 0;
        Some(self.classify(rms))
    }

    fn classify(&mut self, rms: f32) -> bool {
        let calibrating = self.calibration_frames < CALIBRATION_FRAMES;
        if calibrating {
            self.calibration_frames += 1;
            self.calibration_sum += rms;
            if self.calibration_frames == CALIBRATION_FRAMES {
                let measured = self.calibration_sum / CALIBRATION_FRAMES as f32;
                self.noise_floor = measured.min(MAX_CALIBRATED_FLOOR);
            }
            return false;
        }
        let is_speech = rms > (self.noise_floor * 3.0).max(MIN_THRESHOLD);
        if !is_speech {
            // Follows the room quickly when it gets quieter, slowly when it gets louder.
            let rate = if rms < self.noise_floor { 0.1 } else { 0.01 };
            self.noise_floor += (rms - self.noise_floor) * rate;
        }
        is_speech
    }
}
