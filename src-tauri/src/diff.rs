//! The keystrokes that turn the text already typed into the text wanted now: Backspace back to
//! the first character that differs, then type the rest. Characters are Unicode scalar values;
//! one Backspace removes one of them.

/// Press Backspace `backspaces` times, then type `text`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Edit {
    pub backspaces: usize,
    pub text: String,
}

/// The edit that turns `typed` into `desired`: Backspace over everything after their longest
/// common prefix, then type the rest of `desired`. Appending needs no Backspace.
pub fn edit(typed: &str, desired: &str) -> Edit {
    let common: usize = typed
        .chars()
        .zip(desired.chars())
        .take_while(|(left, right)| left == right)
        .map(|(ch, _)| ch.len_utf8())
        .sum();
    Edit {
        backspaces: typed[common..].chars().count(),
        text: desired[common..].to_owned(),
    }
}

/// Removes the last `count` characters of `text` (all of them if it has fewer), as that many
/// Backspaces do in the window.
pub fn delete_back(text: &mut String, count: usize) {
    for _ in 0..count {
        if text.pop().is_none() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the window holds after the edit is applied to `typed`.
    fn applied(typed: &str, edit: &Edit) -> String {
        let mut text = typed.to_owned();
        delete_back(&mut text, edit.backspaces);
        text.push_str(&edit.text);
        text
    }

    fn op(backspaces: usize, text: &str) -> Edit {
        Edit {
            backspaces,
            text: text.to_owned(),
        }
    }

    #[test]
    fn appending_needs_no_backspace() {
        assert_eq!(edit("", "Hallo"), op(0, "Hallo"));
        assert_eq!(edit("Hallo", "Hallo Welt"), op(0, " Welt"));
        assert_eq!(edit("Hallo Welt", "Hallo Welt"), op(0, ""));
    }

    #[test]
    fn a_change_deletes_back_to_the_first_differing_character() {
        // S1, de02_agent: "Für" became "Führ" in the rewrite after the stop.
        assert_eq!(
            edit("Für den Test", "Führ den Test."),
            op(10, "hr den Test.")
        );
        // A self-correction the rewrite removed at the end.
        assert_eq!(edit("Hallo Welt, nein", "Hallo Welt"), op(6, ""));
    }

    #[test]
    fn umlauts_and_other_multibyte_characters_count_once() {
        assert_eq!(edit("Grüße", "Grüsse"), op(2, "sse"));
        assert_eq!(edit("Straße ä", "Straße ö"), op(1, "ö"));
        // A character outside the Basic Multilingual Plane is one scalar value, one Backspace.
        assert_eq!(edit("a\u{1F600}", "a"), op(1, ""));
        // A combining accent is its own scalar value.
        assert_eq!(edit("Cafe\u{301}", "Café"), op(2, "é"));
    }

    #[test]
    fn a_case_only_change_is_corrected() {
        // S1, de07_agent_mixed: "Kannst" became "kannst".
        assert_eq!(edit("Kannst du", "kannst du"), op(9, "kannst du"));
        // S1, de04_runon: "Samstagnachmittag. Und" became "Samstagnachmittag, und".
        assert_eq!(
            edit("Samstagnachmittag. Und", "Samstagnachmittag, und"),
            op(5, ", und")
        );
    }

    #[test]
    fn applying_the_edit_always_gives_the_desired_text() {
        let pairs = [
            ("", ""),
            ("", "Hallo"),
            ("Hallo", ""),
            ("Hallo", "Hallo Welt"),
            ("Für den Test", "Führ den Test."),
            ("Grüße", "Grüsse"),
            ("Kannst du", "kannst du"),
            ("npm-install", "npm install"),
            ("a\u{1F600}b", "a\u{1F601}b"),
        ];
        for (typed, desired) in pairs {
            assert_eq!(
                applied(typed, &edit(typed, desired)),
                desired,
                "{typed:?} -> {desired:?}"
            );
        }
    }

    #[test]
    fn delete_back_removes_scalar_values_and_stops_at_the_start() {
        let mut text = "Grüße".to_owned();
        delete_back(&mut text, 2);
        assert_eq!(text, "Grü");
        delete_back(&mut text, 10);
        assert_eq!(text, "");
    }
}
