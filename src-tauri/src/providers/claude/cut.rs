//! When to cut the dictation into the next voice stream (spec D1, the "tee" rule). Pure logic: it
//! hears the audio through `VoiceActivity` and is told the current stream's latest text.

use super::sentences::ends_sentence;
use crate::audio::TARGET_RATE;
use crate::providers::voice_activity::{VoiceActivity, FRAME_MS};

/// Silence after which a pause may end a sentence (T).
pub const PAUSE_MS: u32 = 300;
/// How long a tee waits for the current stream to mark a sentence end (W).
pub const TEE_WINDOW_MS: u32 = 1_000;
/// Speech the current stream needs before a pause can cut it.
pub const MIN_SPEECH_MS: u32 = 250;

/// What the dictation does after a chunk of audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Send audio to the spare as well, from this chunk on (it may hold the next sentence's start).
    StartTee,
    /// Close the current stream; the spare becomes the current stream. `tee`: the spare already
    /// has the audio since the tee started, and the old stream's text is trimmed (D3).
    Cut { tee: bool },
    /// The window passed without a sentence end: discard the spare and open a new one.
    EndTee,
}

/// A tee in progress.
#[derive(Debug, Clone, Copy)]
struct Tee {
    /// Audio time when it started, in samples.
    started: u64,
    /// Speech heard since it started; it belongs to the next stream if the tee ends in a cut.
    speech_ms: u32,
}

#[derive(Default)]
pub struct CutRule {
    voice: VoiceActivity,
    /// Audio heard so far, in samples.
    clock: u64,
    /// Speech in the current stream.
    speech_ms: u32,
    /// Silence since the last speech frame; counts only once speech was heard.
    silence_ms: u32,
    heard_speech: bool,
    /// This pause has been decided (a cut, a tee, or an ended tee); the next speech frame clears it.
    decided: bool,
    tee: Option<Tee>,
}

impl CutRule {
    /// True while audio goes to the spare as well.
    pub fn teeing(&self) -> bool {
        self.tee.is_some()
    }

    /// The spare is gone during a tee: the tee ends, the current stream goes on.
    pub fn spare_lost(&mut self) {
        self.tee = None;
    }

    /// Hears one chunk and decides with the current stream's latest
    /// text whether to tee or cut. `spare_ready`: a spare is connected.
    pub fn push(&mut self, samples: &[i16], latest: &str, spare_ready: bool) -> Option<Decision> {
        for &sample in samples {
            if let Some(is_speech) = self.voice.push(sample) {
                self.frame(is_speech);
            }
        }
        self.clock += samples.len() as u64;
        let sentence_ended = ends_sentence(latest);
        if let Some(tee) = self.tee {
            // `decided` stays as it is: still set if the pause that started the tee goes on, cleared
            // if the speaker went on during the tee. The window comes first: a mark first seen once
            // it has passed ends the tee instead of cutting.
            if !spare_ready || self.elapsed_ms(tee.started) >= u64::from(TEE_WINDOW_MS) {
                self.tee = None;
                return Some(Decision::EndTee);
            }
            if sentence_ended {
                self.tee = None;
                self.speech_ms = tee.speech_ms;
                return Some(Decision::Cut { tee: true });
            }
            return None;
        }
        let pause = self.silence_ms >= PAUSE_MS && self.speech_ms >= MIN_SPEECH_MS;
        if self.decided || !pause || !spare_ready {
            return None;
        }
        self.decided = true;
        if sentence_ended {
            self.speech_ms = 0;
            return Some(Decision::Cut { tee: false });
        }
        self.tee = Some(Tee {
            started: self.clock,
            speech_ms: 0,
        });
        Some(Decision::StartTee)
    }

    fn frame(&mut self, is_speech: bool) {
        if is_speech {
            self.heard_speech = true;
            self.silence_ms = 0;
            self.decided = false;
            self.speech_ms += FRAME_MS;
            if let Some(tee) = self.tee.as_mut() {
                tee.speech_ms += FRAME_MS;
            }
        } else if self.heard_speech {
            self.silence_ms += FRAME_MS;
        }
    }

    fn elapsed_ms(&self, since: u64) -> u64 {
        (self.clock - since) * 1_000 / u64::from(TARGET_RATE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 ms chunks, as in the S2 probe.
    const CHUNK_MS: u32 = 10;

    fn speech(ms: u32) -> Vec<Vec<i16>> {
        let samples: Vec<i16> = (0..ms * 16)
            .map(|i| if (i / 8) % 2 == 0 { 3_000 } else { -3_000 })
            .collect();
        samples
            .chunks((CHUNK_MS * 16) as usize)
            .map(<[i16]>::to_vec)
            .collect()
    }

    fn silence(ms: u32) -> Vec<Vec<i16>> {
        vec![vec![0; (CHUNK_MS * 16) as usize]; (ms / CHUNK_MS) as usize]
    }

    /// Feeds chunks with the same latest text and spare state; returns each decision with the
    /// audio time (ms since the first chunk fed by this call) at which it came.
    fn feed(
        rule: &mut CutRule,
        chunks: Vec<Vec<i16>>,
        latest: &str,
        spare_ready: bool,
    ) -> Vec<(u32, Decision)> {
        let mut decisions = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            if let Some(decision) = rule.push(chunk, latest, spare_ready) {
                decisions.push(((index as u32 + 1) * CHUNK_MS, decision));
            }
        }
        decisions
    }

    /// Calibrated for 200 ms, then `speech_ms` of speech.
    fn after_speech(speech_ms: u32) -> CutRule {
        let mut rule = CutRule::default();
        assert!(feed(&mut rule, silence(200), "", true).is_empty());
        assert!(feed(&mut rule, speech(speech_ms), "Hallo", true).is_empty());
        rule
    }

    #[test]
    fn a_pause_cuts_at_once_when_the_interim_already_ends_a_sentence() {
        let mut rule = after_speech(1_000);
        let decisions = feed(&mut rule, silence(600), "Hallo Welt.", true);
        assert_eq!(decisions, [(PAUSE_MS, Decision::Cut { tee: false })]);
        assert!(!rule.teeing());
    }

    #[test]
    fn a_tee_starts_at_300_ms_of_silence_after_enough_speech() {
        let mut rule = after_speech(1_000);
        let decisions = feed(&mut rule, silence(600), "Hallo Welt", true);
        assert_eq!(decisions, [(PAUSE_MS, Decision::StartTee)]);
        assert!(rule.teeing());
    }

    #[test]
    fn no_tee_after_too_little_speech() {
        let mut rule = after_speech(MIN_SPEECH_MS - 10);
        assert!(feed(&mut rule, silence(800), "Hallo", true).is_empty());
        // Enough speech: the same pause starts a tee.
        let mut rule = after_speech(MIN_SPEECH_MS + 10);
        assert_eq!(
            feed(&mut rule, silence(800), "Hallo", true),
            [(PAUSE_MS, Decision::StartTee)]
        );
    }

    #[test]
    fn a_shorter_pause_starts_nothing() {
        let mut rule = after_speech(1_000);
        assert!(feed(&mut rule, silence(PAUSE_MS - 20), "Hallo", true).is_empty());
        assert!(feed(&mut rule, speech(500), "Hallo Welt", true).is_empty());
    }

    #[test]
    fn a_sentence_end_within_the_window_cuts_with_the_tee() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        assert!(rule.teeing());
        // The speaker goes on; the server marks the sentence end 700 ms into the tee.
        assert!(feed(&mut rule, silence(100), "Hallo Welt", true).is_empty());
        assert!(feed(&mut rule, speech(590), "Hallo Welt", true).is_empty());
        assert_eq!(
            feed(&mut rule, speech(10), "Hallo Welt.", true),
            [(10, Decision::Cut { tee: true })]
        );
        assert!(!rule.teeing());
    }

    #[test]
    fn a_sentence_end_first_seen_after_the_window_ends_the_tee() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        assert!(feed(&mut rule, silence(TEE_WINDOW_MS - 10), "Hallo Welt", true).is_empty());
        // The mark comes with the chunk that reaches the window: too late, no cut.
        assert_eq!(
            feed(&mut rule, silence(10), "Hallo Welt.", true),
            [(10, Decision::EndTee)]
        );
        assert!(!rule.teeing());
    }

    #[test]
    fn a_sentence_end_seen_just_inside_the_window_still_cuts() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        assert!(feed(&mut rule, silence(TEE_WINDOW_MS - 20), "Hallo Welt", true).is_empty());
        assert_eq!(
            feed(&mut rule, silence(10), "Hallo Welt.", true),
            [(10, Decision::Cut { tee: true })]
        );
    }

    #[test]
    fn the_speech_in_the_tee_counts_for_the_next_stream() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        feed(&mut rule, speech(MIN_SPEECH_MS), "Hallo Welt", true);
        assert_eq!(
            feed(&mut rule, silence(10), "Hallo Welt.", true),
            [(10, Decision::Cut { tee: true })]
        );
        // The next stream already has 250 ms of speech: its first pause can cut it.
        assert_eq!(
            feed(&mut rule, silence(PAUSE_MS), "Wie geht's?", true),
            [(PAUSE_MS, Decision::Cut { tee: false })]
        );
    }

    #[test]
    fn a_tee_without_a_sentence_end_ends_after_the_window() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        let decisions = feed(&mut rule, silence(1_500), "Hallo Welt,", true);
        assert_eq!(decisions, [(TEE_WINDOW_MS, Decision::EndTee)]);
        assert!(!rule.teeing());
        // The same pause does not start another tee, even when the mark comes late.
        assert!(feed(&mut rule, silence(500), "Hallo Welt.", true).is_empty());
        // The next pause after more speech does.
        feed(&mut rule, speech(500), "Hallo Welt, und", true);
        assert_eq!(
            feed(&mut rule, silence(PAUSE_MS), "Hallo Welt, und", true),
            [(PAUSE_MS, Decision::StartTee)]
        );
    }

    #[test]
    fn no_cut_and_no_tee_while_no_spare_is_connected() {
        let mut rule = after_speech(1_000);
        assert!(feed(&mut rule, silence(600), "Hallo Welt.", false).is_empty());
        let mut rule = after_speech(1_000);
        assert!(feed(&mut rule, silence(600), "Hallo Welt", false).is_empty());
        assert!(!rule.teeing());
        // Once the spare is connected, the pause that is still going on cuts.
        assert_eq!(
            feed(&mut rule, silence(10), "Hallo Welt.", true),
            [(10, Decision::Cut { tee: false })]
        );
    }

    #[test]
    fn a_tee_ends_when_the_spare_is_lost() {
        let mut rule = after_speech(1_000);
        feed(&mut rule, silence(PAUSE_MS), "Hallo Welt", true);
        assert!(rule.teeing());
        rule.spare_lost();
        assert!(!rule.teeing());
        assert!(feed(&mut rule, silence(100), "Hallo Welt.", true).is_empty());
    }

    #[test]
    fn a_comma_or_colon_never_cuts() {
        for latest in ["Hallo Welt,", "Wichtig:"] {
            let mut rule = after_speech(1_000);
            let decisions = feed(&mut rule, silence(2_000), latest, true);
            assert_eq!(
                decisions,
                [
                    (PAUSE_MS, Decision::StartTee),
                    (PAUSE_MS + TEE_WINDOW_MS, Decision::EndTee)
                ],
                "{latest}"
            );
        }
    }
}
