//! The sound cards in the order in which a person looks for theirs. ALSA lists every way to its devices as well, rate
//! converters and the like first: those come last, and only when they are asked for.

/// What a row of the list stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// By its place in the list as the engine gave it.
    Card(usize),
    /// No card at all.
    Silent,
    /// Shows or hides the rows below it.
    More,
}

/// Ways to change the sound on its way that ALSA lists as devices, and the one that swallows it.
const PLUMBING: [&str; 9] = ["null", "lavrate", "samplerate", "speexrate", "speex", "upmix", "vdownmix", "oss", "a52"];
const SERVERS: [&str; 3] = ["pipewire", "pulse", "jack"];

/// Where a device stands among those a person may want; None for the rest.
fn rank(name: &str, words: &str) -> Option<usize> {
    let server = SERVERS.iter().position(|server| *server == name);
    match name.split_once(':') {
        None if name == "default" => Some(0),
        None if server.is_some() => server.map(|at| at + 1),
        None if PLUMBING.contains(&name) => None,
        // One that the user has set up for himself.
        None => Some(SERVERS.len() + 1),
        // What has loudspeakers comes before the screens.
        Some(("hw" | "plughw", _)) => Some(SERVERS.len() + 2 + usize::from(words.contains("HDMI"))),
        Some(_) => None,
    }
}

/// The part of the name that says which card and which of its outputs it is.
fn address(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, address)| address)
}

/// The rows, and how many cards stand below [`Row::More`]. `all` shows those too.
pub fn rows(cards: &[(String, String)], all: bool) -> (Vec<Row>, usize) {
    let mut wanted = Vec::new();
    let mut rest = Vec::new();
    for (at, (name, words)) in cards.iter().enumerate() {
        match rank(name, words) {
            // Both ways to an output stand together, the direct one first, where the direct one was listed.
            Some(rank) => {
                let place = cards.iter().position(|(other, _)| address(other) == address(name)).unwrap_or(at);
                wanted.push((rank, place, name.starts_with("plughw:"), at));
            }
            None => rest.push(Row::Card(at)),
        }
    }
    wanted.sort_unstable();
    let mut rows: Vec<Row> = wanted.iter().map(|(.., at)| Row::Card(*at)).collect();
    rows.push(Row::Silent);
    let more = rest.len();
    if wanted.is_empty() {
        rows.extend(rest);
        return (rows, 0);
    }
    if more > 0 {
        rows.push(Row::More);
        rows.extend(rest.into_iter().filter(|_| all));
    }
    (rows, more)
}

/// Whether the card stands among those that are hidden at first.
pub fn is_hidden(cards: &[(String, String)], name: &str) -> bool {
    let at = cards.iter().position(|(card, _)| card == name);
    at.is_some_and(|at| !rows(cards, false).0.contains(&Row::Card(at)))
}

/// What a person calls it, and a word on how it is reached.
pub fn words(name: &str, words: &str) -> (String, String) {
    if name == "default" {
        let now = words.split_once("(currently ").and_then(|(_, now)| now.strip_suffix(')'));
        return ("Default output".into(), now.map_or(String::new(), |now| format!("now {now}")));
    }
    let way = match name.split_once(':') {
        Some(("hw", _)) => "direct",
        Some(("plughw", _)) => "with conversions",
        _ if words.is_empty() => return (name.to_owned(), String::new()),
        Some(_) => return (words.to_owned(), name.to_owned()),
        None => return (words.to_owned(), if PLUMBING.contains(&name) { name.to_owned() } else { String::new() }),
    };
    // The last part of the description says in many words what the way says.
    let plain = words.rsplit_once(", ").map_or(words, |(plain, _)| plain);
    (if plain.is_empty() { name } else { plain }.to_owned(), way.to_owned())
}

/// Why a card did not open, with what to do about it where that is known.
pub fn reason(why: &str) -> String {
    let why = why.trim_end_matches('.');
    if why.to_lowercase().contains("busy") {
        return format!("{why}. Another program has it to itself; Default output shares it.");
    }
    format!("{why}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(name, words)| ((*name).to_owned(), (*words).to_owned())).collect()
    }

    fn names<'a>(cards: &'a [(String, String)], all: bool) -> Vec<&'a str> {
        let name = |row| match row {
            Row::Card(at) => cards[at].0.as_str(),
            Row::Silent => "-",
            Row::More => "+",
        };
        rows(cards, all).0.into_iter().map(name).collect()
    }

    #[test]
    fn the_default_comes_first_then_servers_then_each_output_with_both_its_ways() {
        let cards = cards(&[
            ("null", "Discard"),
            ("lavrate", "Rate Converter"),
            ("jack", "J"),
            ("pulse", "P"),
            ("default", "Default ALSA Output"),
            ("hw:CARD=A,DEV=3", "A, HDMI 1, Direct"),
            ("hw:CARD=B,DEV=0", "B, Analog, Direct"),
            ("plughw:CARD=A,DEV=3", "A, HDMI 1, Conversions"),
            ("plughw:CARD=B,DEV=0", "B, Analog, Conversions"),
            ("front:CARD=B,DEV=0", "B, Analog, Front"),
            ("studio", ""),
        ]);
        let first = [
            "default", "pulse", "jack", "studio", "hw:CARD=B,DEV=0", "plughw:CARD=B,DEV=0", "hw:CARD=A,DEV=3", "plughw:CARD=A,DEV=3",
            "-", "+",
        ];
        assert_eq!(names(&cards, false), first);
        assert_eq!(names(&cards, true), [&first[..], &["null", "lavrate", "front:CARD=B,DEV=0"]].concat());
        assert_eq!(rows(&cards, false).1, 3);
        assert!(is_hidden(&cards, "null") && !is_hidden(&cards, "studio") && !is_hidden(&cards, "gone"));
    }

    #[test]
    fn with_nothing_but_plumbing_all_of_it_is_shown() {
        assert_eq!(names(&cards(&[("null", "Nothing")]), false), ["-", "null"]);
        assert_eq!(names(&[], false), ["-"]);
    }

    #[test]
    fn a_card_is_called_by_its_plain_name() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(words("hw:CARD=A,DEV=0", "Box, Analog, Direct hardware device"), pair("Box, Analog", "direct"));
        assert_eq!(words("plughw:CARD=A,DEV=0", "Box, Analog, With all"), pair("Box, Analog", "with conversions"));
        assert_eq!(words("hw:CARD=A,DEV=0", ""), pair("hw:CARD=A,DEV=0", "direct"));
        assert_eq!(words("default", "Default ALSA Output (currently Some Server)"), pair("Default output", "now Some Server"));
        assert_eq!(words("front:CARD=A", "Box, Front"), pair("Box, Front", "front:CARD=A"));
        assert_eq!(words("mine", ""), pair("mine", ""));
    }
}
