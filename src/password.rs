//! What makes a password too weak. Kept in sync with `web/src/lib/password.ts`,
//! they are tested with the same examples in `tests/passwords.json`.

pub const MIN_LENGTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    Short,
    Long,
    /// Among the first that anyone would try.
    Common,
    /// Little more than the name or email address of the user.
    Personal,
}

impl Problem {
    pub fn message(self) -> &'static str {
        match self {
            Self::Short => "Use a password of at least 8 characters",
            Self::Long => "Use a password of at most 256 characters",
            Self::Common => "This password is too easy to guess, try a few random words",
            Self::Personal => "Don't use your name or email address as your password",
        }
    }
}

const COMMON: &[&str] = &[
    "password",
    "passwort",
    "wachtwoord",
    "welcome",
    "welkom",
    "letmein",
    "iloveyou",
    "admin",
    "administrator",
    "changeme",
    "secret",
    "sunshine",
    "princess",
    "football",
    "baseball",
    "superman",
    "batman",
    "monkey",
    "dragon",
    "master",
    "shadow",
    "trustno",
    "whatever",
    "starwars",
    "login",
    "test",
    "testtest",
    "user",
    "guest",
    "default",
    "wobbo",
    "qwerty",
    "azerty",
    "qwertz",
];
const SEQUENCES: &[&str] = &[
    "01234567890",
    "abcdefghijklmnopqrstuvwxyz",
    "qwertyuiopasdfghjklzxcvbnm",
];

/// `personal` is the name and email address of the user, as far as known.
pub fn problem(password: &str, personal: &[&str]) -> Option<Problem> {
    let password = password.to_lowercase();
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return Some(Problem::Short);
    }
    if length > 256 {
        return Some(Problem::Long);
    }

    let mut distinct: Vec<char> = password.chars().collect();
    distinct.sort_unstable();
    distinct.dedup();
    let reversed: String = password.chars().rev().collect();
    let sequence = SEQUENCES
        .iter()
        .any(|sequence| sequence.contains(&password) || sequence.contains(&reversed));
    // Dates and phone numbers.
    let number = length < 12 && password.chars().all(|c| c.is_ascii_digit());
    let word: String = password
        .trim_matches(|c: char| !c.is_alphabetic())
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | '!' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            c => c,
        })
        .collect();
    if distinct.len() < 4 || sequence || number || COMMON.contains(&word.as_str()) {
        return Some(Problem::Common);
    }

    let mut rest = password.clone();
    for text in personal {
        // Without the domain, which says little about the user.
        let text = text.split('@').next().unwrap_or_default().to_lowercase();
        for part in text.split(|c: char| !c.is_alphanumeric()) {
            if part.chars().count() >= 3 {
                rest = rest.replace(part, "");
            }
        }
    }
    let left = rest.chars().filter(|c| c.is_alphanumeric()).count();
    (rest != password && left < 6).then_some(Problem::Personal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples() {
        let examples: Vec<(String, Option<String>)> =
            serde_json::from_str(include_str!("../tests/passwords.json")).unwrap();
        for (password, expected) in examples {
            let found = problem(&password, &["Anna Smith", "anna@example.com"]);
            let found = found.map(|problem| format!("{problem:?}").to_lowercase());
            assert_eq!(found, expected, "{password}");
        }
        assert_eq!(problem(&"long ".repeat(60), &[]), Some(Problem::Long));
    }
}
