//! The words a font is called by: `Semi`, `Bold` and `MT` of `SemiBoldMT`.
//! `Blackadder` is not black, and `Monotype` is a foundry.

use super::fallback::Named;

/// What is told apart at the end of a name all in one case, which has no
/// capitals to say where its words start.
const LAST_WORDS: [&str; 18] = [
    "bold", "black", "heavy", "demi", "italic", "oblique", "mono", "icons", "iconfont", "light",
    "medium", "regular", "roman", "mt", "ps", "std", "pro", "bt",
];

const BOLD: [&str; 7] = [
    "bold",
    "semibold",
    "demibold",
    "extrabold",
    "ultrabold",
    "black",
    "heavy",
];

/// What `name`, with no subset tag, says of the look of its font.
pub(super) fn named(name: &str) -> Named {
    let words = words(name);
    let has = |all: &[&str]| words.iter().any(|word| all.contains(&word.as_str()));
    let followed =
        |word: &str, by: &str| words.windows(2).any(|two| two[0] == word && two[1] == by);
    let families = Named::by_letters(&name.to_ascii_lowercase());
    Named {
        fixed: families.courier
            || has(&["monospace", "monospaced"])
            || has(&["mono"]) && !followed("mono", "type"),
        bold: has(&BOLD)
            || has(&["bolditalic", "boldoblique"])
            || has(&["demi"]) && !followed("demi", "light"),
        italic: has(&["italic", "oblique", "bolditalic", "boldoblique"]),
        ..families
    }
}

/// Whether `name` is that of a font of icons, going by the word.
pub(crate) fn is_of_icons(name: &str) -> bool {
    let family = name.split(['-', ',']).next().unwrap_or_default();
    let words = words(name);
    family.to_ascii_lowercase().ends_with("icons")
        || words
            .iter()
            .any(|word| word == "icons" || word == "iconfont")
        || (words.windows(2)).any(|two| two[0] == "icon" && two[1] == "font")
}

/// In lower case.
fn words(name: &str) -> Vec<String> {
    name.split(|char: char| !char.is_ascii_alphabetic())
        .flat_map(|piece| {
            let is_capital = |char: char| char.is_ascii_uppercase();
            if piece.chars().all(is_capital) || !piece.contains(is_capital) {
                in_one_case(piece)
            } else {
                in_two_cases(piece)
            }
        })
        .collect()
}

fn in_one_case(piece: &str) -> Vec<String> {
    let piece = piece.to_ascii_lowercase();
    let mut rest = piece.as_str();
    let mut words = Vec::new();
    while let Some((before, last)) =
        (LAST_WORDS.iter()).find_map(|word| Some((rest.strip_suffix(word)?, *word)))
    {
        words.push(last.to_string());
        rest = before;
    }
    if !rest.is_empty() {
        words.push(rest.to_string());
    }
    words.reverse();
    words
}

/// A word starts at a capital after a small letter, and at the last of several
/// capitals before one: `IBM`, `Plex`, `Mono`.
fn in_two_cases(piece: &str) -> Vec<String> {
    let bytes = piece.as_bytes();
    let mut starts = vec![0];
    starts.extend((1..bytes.len()).filter(|&at| {
        let is_small = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_lowercase);
        bytes[at].is_ascii_uppercase() && (is_small(at - 1) || is_small(at + 1))
    }));
    starts.push(bytes.len());
    (starts.windows(2))
        .map(|ends| piece[ends[0]..ends[1]].to_ascii_lowercase())
        .collect()
}
