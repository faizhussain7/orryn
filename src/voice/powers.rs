use super::router::{matches, simple};
use super::words::LANGUAGES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glance {
    Look,
    Reply,
}

const REPLY: [&str; 24] = [
    "reply to this", "reply to that", "answer this message", "answer this email", "write a reply", "respond to this",
    "responde a esto", "responde a este mensaje", "reponds a ca", "reponds a ce message", "antworte darauf",
    "antworte auf diese nachricht", "rispondi a questo", "responda isto", "responda a esta mensagem", "ответь на это",
    "رد على هذا", "رد على هذه الرساله", "इसका जवाब दो", "इस मैसेज का जवाब", "اس کا جواب دو", "回复这个", "これに返信", "balas pesan ini",
];

const LOOK: [&str; 53] = [
    "on my screen", "on the screen", "on this screen", "this screen", "my screen", "this page", "this article", "this email",
    "this message", "this conversation", "this post", "this website", "this tab", "what am i looking at", "what is this about",
    "en mi pantalla", "en la pantalla", "esta pagina", "este articulo", "este mensaje", "mon ecran", "l ecran", "cette page",
    "cet article", "ce message", "meinem bildschirm", "dem bildschirm", "diese seite", "diesen artikel", "diese nachricht",
    "sullo schermo", "questa pagina", "na tela", "esta tela", "esta mensagem", "на экране", "эту страницу", "эта страница",
    "على الشاشه", "على الشاشة", "هذه الصفحة", "स्क्रीन पर", "यह पेज", "इस पेज", "اسکرین پر", "屏幕上", "这个页面", "画面に",
    "このページ", "화면에", "이 페이지", "ekrandaki", "di layar",
];

fn holds(text: &str, phrases: &[&str]) -> bool {
    let spaced = format!(" {text} ");
    phrases.iter().any(|phrase| {
        let phrase = simple(phrase);
        if phrase.is_ascii() {
            spaced.contains(&format!(" {phrase} "))
        } else {
            text.contains(&phrase)
        }
    })
}

pub fn glance(text: &str) -> Option<Glance> {
    let text = simple(text);
    if text.chars().count() > 160 {
        None
    } else if holds(&text, &REPLY) {
        Some(Glance::Reply)
    } else if holds(&text, &LOOK) {
        Some(Glance::Look)
    } else {
        None
    }
}

fn language(word: &str) -> Option<&'static str> {
    let word = match word {
        "mandarin" => "chinese",
        "farsi" => "persian",
        "bangla" => "bengali",
        other => other,
    };
    LANGUAGES.iter().find(|one| simple(one.name) == word).map(|one| one.code)
}

pub fn pair(text: &str, now: &str) -> Option<(String, String)> {
    let text = simple(text);
    let words: Vec<&str> = text.split(' ').collect();
    let asks = ["translate", "translator", "translation", "interpret", "interpreter", "translating"];
    if words.len() > 14 || !words.iter().any(|word| asks.contains(word)) {
        return None;
    }
    let named: Vec<&'static str> = words.iter().filter_map(|word| language(word)).collect();
    let live = ["between", "live", "everything", "interpret", "interpreter", "translator", "translating", "mode", "conversation"];
    let both = holds(&text, &["what i say", "what they say", "what we say", "for me"]);
    if !words.iter().any(|word| live.contains(word)) && !both {
        return None;
    }
    let (one, two) = match named.as_slice() {
        [one, two, ..] => (*one, *two),
        [one] => (now, *one),
        [] => return None,
    };
    (one != two).then(|| (one.to_string(), two.to_string()))
}

pub fn ends_pair(text: &str) -> bool {
    matches(
        &simple(text),
        &["stop translating", "stop the translation", "end translation", "stop translation", "stop interpreting", "turn off translation"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_read_only_when_someone_points_at_it() {
        for text in ["What's on my screen?", "Summarize this page.", "¿Qué hay en la pantalla?", "इस पेज में क्या है"] {
            assert_eq!(glance(text), Some(Glance::Look), "{text}");
        }
        for text in ["Reply to this saying I'll be late", "antworte darauf"] {
            assert_eq!(glance(text), Some(Glance::Reply), "{text}");
        }
        for text in ["how big is a phone screen", "tell me a joke", "write an email to sam"] {
            assert_eq!(glance(text), None, "{text}");
        }
    }

    #[test]
    fn live_translation_starts_only_when_asked_for() {
        let pair_of = |text| pair(text, "en").map(|(a, b)| format!("{a} {b}"));
        assert_eq!(pair_of("translate between English and Hindi").as_deref(), Some("en hi"));
        assert_eq!(pair_of("Be my interpreter for Spanish").as_deref(), Some("en es"));
        assert_eq!(pair_of("start live translation to French").as_deref(), Some("en fr"));
        assert_eq!(pair_of("translate good morning to Spanish"), None);
        assert_eq!(pair_of("how do you say hello in Hindi"), None);
        assert!(ends_pair("Stop translating."));
        assert!(!ends_pair("stop"));
    }
}
