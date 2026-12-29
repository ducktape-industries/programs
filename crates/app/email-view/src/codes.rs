//! The code a mail brings to sign in with, found in what its envelope says, so that it is copied from the
//! list without the mail being opened.
use email_contract::Envelope;
use view::as_is;

/// What a mail with a code calls it, in lower case.
const CALLED: [&str; 12] = [
    "code",
    "otp",
    "one-time",
    "verification",
    "verify",
    as_is!("인증"),
    as_is!("코드"),
    as_is!("コード"),
    as_is!("認証"),
    as_is!("验证码"),
    as_is!("驗證碼"),
    as_is!("código"),
];

fn is_digits(word: &str, count: usize) -> bool {
    word.len() == count && word.bytes().all(|byte| byte.is_ascii_digit())
}

/// A word that is a code by itself: four to eight digits, whole or in two halves, or as many capitals and
/// digits together. A year is none.
fn is_a_code(word: &str) -> bool {
    let joined: String = word.chars().filter(|letter| *letter != '-').collect();
    let hyphens = word.len() - joined.len();
    let is_long = (4..=8).contains(&joined.len());
    let digits = joined.bytes().filter(u8::is_ascii_digit).count();
    if digits == joined.len() {
        let is_whole = hyphens == 0 && !(joined.len() == 4 && joined.starts_with("20"));
        let halves = word.split_once('-');
        let is_halved = halves.is_some_and(|(one, other)| {
            one.len() > 2 && is_digits(one, other.len()) && is_digits(other, one.len())
        });
        return is_long && (is_whole || is_halved);
    }
    let is_written_so = |byte: u8| byte.is_ascii_digit() || byte.is_ascii_uppercase();
    is_long && hyphens < 2 && digits > 1 && joined.bytes().all(is_written_so)
}

fn found_in(line: &str) -> Option<String> {
    let is_around = |letter: char| !letter.is_alphanumeric();
    let words = line.split_whitespace();
    let words: Vec<&str> = words.map(|word| word.trim_matches(is_around)).collect();
    let whole = words.iter().find(|word| is_a_code(word));
    let halves = || {
        let mut halves = words.windows(2);
        let halves = halves.find(|two| is_digits(two[0], 3) && is_digits(two[1], 3));
        halves.map(<[&str]>::concat)
    };
    whole.map(|word| (*word).to_owned()).or_else(halves)
}

/// The code an envelope brings, where it says that it brings one.
pub(crate) fn code_in(envelope: &Envelope) -> Option<String> {
    let Envelope {
        subject,
        first_words,
        ..
    } = envelope;
    let said = [subject, first_words].map(|line| line.to_lowercase());
    let is_called = |called: &str| said.iter().any(|line| line.contains(called));
    if !CALLED.into_iter().any(is_called) {
        return None;
    }
    found_in(subject).or_else(|| found_in(first_words))
}

#[test]
fn a_code_is_found_where_a_mail_says_it_brings_one_and_no_other_number_is() {
    let code = |subject: &str, first_words: &str| {
        code_in(&Envelope {
            from: email_contract::Person {
                name: String::new(),
                address: "no-reply@example.com".into(),
            },
            sender: email_contract::Sender::Confirmed,
            to: Vec::new(),
            subject: subject.into(),
            first_words: first_words.into(),
            files: 0,
        })
    };
    let brings = [
        ("Your sign-in code is 418927", "", "418927"),
        (
            "Sign in",
            "Enter this code: 418 927. It works once.",
            "418927",
        ),
        ("Verify it's you", "Use 418-927 to go on", "418-927"),
        ("G-418927 is your verification code", "", "G-418927"),
        (
            "[예시] 인증번호 안내",
            "인증번호는 4189입니다 [4189]",
            "4189",
        ),
        ("Your code", "Type WDJB-7K2M on the page", "WDJB-7K2M"),
    ];
    for (subject, first_words, brought) in brings {
        assert_eq!(code(subject, first_words).as_deref(), Some(brought));
    }
    let bring_none = [
        ("Invoice 418927", "Where do I find it?"),
        (
            "New verification rules",
            "They begin on 2027-01-15, in 2027.",
        ),
        ("Your code of conduct", "Call +1 (202) 555-0143 or 12"),
        (
            "Discount code inside",
            "It takes $5,000 off until 12/31/2026",
        ),
    ];
    for (subject, first_words) in bring_none {
        assert_eq!(code(subject, first_words), None, "{subject}");
    }
}
