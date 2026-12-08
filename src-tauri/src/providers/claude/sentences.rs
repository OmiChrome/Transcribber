//! Sentence ends in recognised text and the trim of a stream cut during a tee (spec D3): the old
//! stream also hears the first words of the next sentence, which belong to the next stream.

/// Characters that may follow the sentence mark at the end of a word: closing quotes, a bracket.
const CLOSERS: &[char] = &['"', '\'', '\u{201D}', '\u{201C}', '\u{BB}', ')'];

/// Whether a word ends a sentence: it ends with . ? or !, possibly followed by closing quotes or a
/// bracket.
fn is_sentence_end(word: &str) -> bool {
    word.trim_end_matches(CLOSERS).ends_with(['.', '?', '!'])
}

/// The words of `text` with their byte offsets.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let start = text.as_ptr() as usize;
    text.split_whitespace()
        .map(move |word| (word.as_ptr() as usize - start, word))
}

/// Whether the text's last word ends a sentence.
pub fn ends_sentence(text: &str) -> bool {
    text.split_whitespace().last().is_some_and(is_sentence_end)
}

/// How many words of the text end a sentence.
pub fn sentence_ends(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| is_sentence_end(word))
        .count()
}

/// The text up to and including its `k`-th sentence end, and the number of words after it;
/// `None` if it has fewer than `k` sentence ends.
fn split_after(text: &str, k: usize) -> Option<(&str, usize)> {
    let mut found = 0;
    let mut words = words(text);
    for (offset, word) in words.by_ref() {
        if is_sentence_end(word) {
            found += 1;
            if found == k {
                let kept = text[..offset + word.len()].trim_start();
                return Some((kept, words.count()));
            }
        }
    }
    None
}

/// What a stream cut during a tee keeps: everything up to its `k`-th sentence end, where `k` is the
/// number of sentence ends in the interim that decided the cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Trim {
    k: usize,
    /// The interim that decided the cut; it ends at its `k`-th sentence end.
    deciding: String,
}

impl Trim {
    pub fn new(deciding: &str) -> Self {
        Self {
            k: sentence_ends(deciding),
            deciding: deciding.trim().to_owned(),
        }
    }

    /// A later interim of the old stream, without the next sentence's words; `None` while it has
    /// fewer than `k` sentence ends (nothing of it can be shown safely).
    pub fn interim<'a>(&self, text: &'a str) -> Option<&'a str> {
        split_after(text, self.k).map(|(kept, _)| kept)
    }

    /// The segment's text from the old stream's final. Falls back to `last_interim` up to its `k`-th
    /// sentence end (the words kept, the rewrite lost) when the final has fewer than `k` sentence
    /// ends, or when the trim would remove more words from the final than `last_interim` had after
    /// its `k`-th sentence end (the rewrite moved a sentence end).
    pub fn final_text<'a>(&'a self, final_text: &'a str, last_interim: &'a str) -> &'a str {
        let interim_tail = split_after(last_interim, self.k).map_or(0, |(_, after)| after);
        match split_after(final_text, self.k) {
            Some((kept, removed)) if removed <= interim_tail => kept,
            _ => self.without_final(last_interim),
        }
    }

    /// The segment's text when the old stream gave no final: its last interim, trimmed. If even that
    /// has fewer than `k` sentence ends, the deciding interim.
    pub fn without_final<'a>(&'a self, last_interim: &'a str) -> &'a str {
        self.interim(last_interim).unwrap_or(&self.deciding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Stored texts of the S2 tee runs (synthetic speech, invented text):
    // .harness/runs/2026-12-08-sentence-segments/data/T300_tee1000_spare.*.jsonl.
    const HAT: &str = "Also, ich möchte, dass du dir quasi die Einstellungsseite nochmal anschaust, weil da halt der Speicherknopf manchmal nicht reagiert, und zwar vor allem dann, wenn man vorher die Sprache umgestellt hat.";
    const HAT_FINAL: &str = "Also, ich möchte, dass du dir quasi die Einstellungsseite nochmal anschaust, weil da halt der Speichernknopf manchmal nicht reagiert, und zwar vor allem dann, wenn man vorher die Sprache umgestellt hat. Schau";
    const HAELT: &str = "Schau dir bitte zuerst an, wo der Zustand gespeichert wird, also sozusagen die Stelle, an der das Formular seine Werte hält.";
    const LOESUNG: &str = "Wenn du die Ursache gefunden hast, dann schreib erstmal einen Test, der rot ist, und dann machst du ihn grün, und bitte nicht einfach irgendwo eine Verzögerung einbauen, das ist quasi keine Lösung.";

    #[test]
    fn sentence_ends_are_dot_question_and_exclamation_marks_at_word_ends() {
        assert!(ends_sentence("Hallo Welt."));
        assert!(ends_sentence("Wie geht's?  "));
        assert!(ends_sentence("Los!"));
        assert!(ends_sentence("Er sagte „Komm.\u{201C}"));
        assert!(ends_sentence("(siehe oben.)"));
        assert!(!ends_sentence("Ich glaube,"));
        assert!(!ends_sentence("Wichtig:"));
        assert!(!ends_sentence("Version 2.5"));
        assert!(!ends_sentence(""));
        assert_eq!(sentence_ends("Eins. Zwei? Drei! vier"), 3);
        assert_eq!(sentence_ends("Ohne Ende,"), 0);
    }

    #[test]
    fn the_final_is_cut_after_the_kth_sentence_end() {
        let trim = Trim::new(HAT);
        assert_eq!(
            trim.final_text(HAT_FINAL, &format!("{HAT} Schau")),
            &HAT_FINAL[..HAT_FINAL.len() - " Schau".len()]
        );
        let trim = Trim::new(HAELT);
        let final_text = format!("{HAELT} Ich glaube,");
        assert_eq!(trim.final_text(&final_text, &final_text), HAELT);
        let trim = Trim::new(LOESUNG);
        let final_text = format!("{LOESUNG} Und dann");
        assert_eq!(trim.final_text(&final_text, &final_text), LOESUNG);
    }

    #[test]
    fn a_final_without_extra_words_is_kept_whole() {
        let trim = Trim::new(
            "Ich glaube, da wird irgendwas doppelt gesetzt, aber sicher bin ich mir halt nicht.",
        );
        let final_text =
            "Ich glaube, da wird irgendwas doppelt gesetzt, aber sicher bin ich mir halt nicht.";
        assert_eq!(trim.final_text(final_text, final_text), final_text);
    }

    #[test]
    fn k_counts_every_sentence_end_of_the_deciding_interim() {
        let trim = Trim::new("Hallo. Wie geht's?");
        assert_eq!(
            trim.final_text(
                "Hallo. Wie geht es? Schau mal",
                "Hallo. Wie geht's? Schau mal"
            ),
            "Hallo. Wie geht es?"
        );
    }

    #[test]
    fn later_interims_of_the_old_stream_are_trimmed_the_same_way() {
        let trim = Trim::new(HAT);
        assert_eq!(trim.interim(&format!("{HAT} Schau")), Some(HAT));
        assert_eq!(trim.interim(&format!("{HAT} Schau dir")), Some(HAT));
        assert_eq!(trim.interim(HAT), Some(HAT));
        // Fewer sentence ends than the deciding interim: nothing of it can be shown.
        assert_eq!(trim.interim("Also, ich möchte, dass du dir quasi"), None);
    }

    #[test]
    fn a_final_with_fewer_sentence_ends_falls_back_to_the_trimmed_last_interim() {
        let trim = Trim::new("Ich komme morgen.");
        // The rewrite joined the two sentences: no sentence end left in the final.
        let final_text = "Ich komme morgen, schau dir das an";
        assert_eq!(
            trim.final_text(final_text, "Ich komme morgen. Schau dir"),
            "Ich komme morgen."
        );
    }

    #[test]
    fn a_trim_removing_more_words_than_the_last_interim_had_falls_back_to_it() {
        let trim = Trim::new("Ich komme morgen, wenn es geht.");
        // The rewrite put a sentence end inside the first sentence: the trim would remove four
        // words, the last interim had one after its sentence end.
        let final_text = "Ich komme morgen. Wenn es geht. Schau";
        let last_interim = "Ich komme morgen, wenn es geht. Schau";
        assert_eq!(
            trim.final_text(final_text, last_interim),
            "Ich komme morgen, wenn es geht."
        );
    }

    #[test]
    fn without_a_final_the_last_interim_is_trimmed_or_the_deciding_interim_kept() {
        let trim = Trim::new(HAELT);
        assert_eq!(trim.without_final(&format!("{HAELT} Ich glaube,")), HAELT);
        assert_eq!(trim.without_final("Schau dir bitte"), HAELT);
    }
}
