//! The name suggested for an automation from its instructions.

/// A suggested name is cut at a word so it stays one short line on a card.
pub const SUGGESTED_NAME_CHARS: usize = 48;

/// Words a name should not end on once it is cut short.
const TRAILING: [&str; 22] = [
    "a", "an", "and", "any", "at", "by", "for", "from", "in", "into", "its", "of", "on", "or",
    "since", "that", "the", "then", "to", "which", "with", "your",
];

/// A name from the first sentence of the instructions, cut at a word to
/// `SUGGESTED_NAME_CHARS`. `None` when there is nothing to name it by.
pub fn suggested_name(instructions: &str) -> Option<String> {
    let line = instructions.lines().find(|line| !line.trim().is_empty())?;
    let line = line.trim().trim_start_matches(['#', '-', '*', '>', ' ']);
    // A full stop inside a word, as in `v1.2` or `README.md`, ends nothing.
    let sentence_end = line.char_indices().find_map(|(at, c)| {
        let ends = matches!(c, '.' | '!' | '?' | ':' | ';')
            && line[at + c.len_utf8()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
        ends.then_some(at)
    });
    let sentence = &line[..sentence_end.unwrap_or(line.len())];
    let mut words: Vec<&str> = Vec::new();
    let mut used = 0;
    let mut cut = false;
    for word in sentence.split_whitespace() {
        let next = used + word.chars().count() + usize::from(!words.is_empty());
        if next > SUGGESTED_NAME_CHARS {
            cut = true;
            break;
        }
        used = next;
        words.push(word);
    }
    if cut {
        // A name cut after `the` reads as unfinished.
        while words.len() > 1
            && words.last().is_some_and(|word| {
                TRAILING.contains(&word.trim_end_matches(',').to_lowercase().as_str())
            })
        {
            words.pop();
        }
    }
    const ENDINGS: [char; 8] = [',', '.', ':', ';', '!', '?', '-', ' '];
    let name = words.join(" ");
    let name = name.trim_end_matches(ENDINGS);
    if !name.is_empty() {
        return Some(name.to_owned());
    }
    // One word longer than the limit: keep its start rather than nothing.
    let first: String = sentence
        .split_whitespace()
        .next()?
        .trim_end_matches(ENDINGS)
        .chars()
        .take(SUGGESTED_NAME_CHARS)
        .collect();
    (!first.is_empty()).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_first_sentence_cut_at_a_word() {
        let cases = [
            (
                "Check the docs for broken links.",
                "Check the docs for broken links",
            ),
            (
                "Read the Linear issues opened since the last run and reply with a short summary.",
                "Read the Linear issues opened since the last run",
            ),
            (
                "Summarize the pull requests merged into main since the last release.",
                "Summarize the pull requests merged into main",
            ),
            (
                "\n\n  Update dependencies: bump what is safe.\nThen run the tests.",
                "Update dependencies",
            ),
            ("# Nightly sweep\nRun every test.", "Nightly sweep"),
            ("- Review open pull requests", "Review open pull requests"),
            (
                "Upgrade to v1.2 and check README.md",
                "Upgrade to v1.2 and check README.md",
            ),
            (
                "Résumé les notes d'hier, s'il te plaît",
                "Résumé les notes d'hier, s'il te plaît",
            ),
        ];
        for (instructions, name) in cases {
            assert_eq!(suggested_name(instructions).as_deref(), Some(name));
        }
    }

    #[test]
    fn a_name_is_never_longer_than_the_limit() {
        let long = "Summarize ".repeat(30);
        let name = suggested_name(&long).unwrap();
        assert!(name.chars().count() <= SUGGESTED_NAME_CHARS, "{name}");
        assert_eq!(name, "Summarize Summarize Summarize Summarize");

        let one_word = "x".repeat(90);
        assert_eq!(
            suggested_name(&one_word).unwrap().chars().count(),
            SUGGESTED_NAME_CHARS
        );
    }

    #[test]
    fn instructions_with_nothing_to_say_suggest_no_name() {
        for empty in ["", "   ", "\n\n", "...", "# "] {
            assert_eq!(suggested_name(empty), None, "{empty:?}");
        }
    }
}
