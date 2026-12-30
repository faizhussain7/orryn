use chrono::NaiveDate;

use super::Sort;
use super::dates::{self, plain_digits};
use super::intake::is_pdf;
use super::{names, zone};
use crate::platform::scans;

const SIDES: usize = 2;
const TYPED: usize = 40;
const READ: usize = 20_000;
const GAP: &str = "  ";

const KINDS: &[(Sort, &[&str])] = &[
    (Sort::Passport, &["passport", "passeport", "pasaporte", "passaporte", "passaporto", "reisepass", "pasaport", "paspoort", "paspor", "جواز سفر", "جواز السفر", "паспорт", "पासपोर्ट", "پاسپورٹ", "گذرنامه", "护照", "여권", "旅券"]),
    (Sort::Vehicle, &["vehicle registration", "registration certificate", "certificat d'immatriculation", "carte grise", "zulassungsbescheinigung", "fahrzeugschein", "permiso de circulación", "carta di circolazione", "رخصة سير", "رخصة السير", "استمارة", "свидетельство о регистрации тс"]),
    (Sort::Licence, &["driving licence", "driving license", "driver licence", "driver license", "driver's license", "drivers license", "permis de conduire", "führerschein", "patente di guida", "permiso de conducción", "licencia de conducir", "carteira de habilitação", "carta de condução", "rijbewijs", "sürücü belgesi", "رخصة قيادة", "رخصة القيادة", "водительское удостоверение", "ड्राइविंग लाइसेंस"]),
    (Sort::Visa, &["visa", "visum", "visado", "visto", "vize", "تأشيرة", "تاشيرة", "виза", "वीज़ा", "签证"]),
    (Sort::Insurance, &["insurance", "assurance", "versicherung", "versichertenkarte", "seguro", "assicurazione", "sigorta", "التأمين", "تأمين", "страховой", "बीमा"]),
    (Sort::ResidentId, &["resident", "residence permit", "residence card", "iqama", "titre de séjour", "aufenthaltstitel", "permiso de residencia", "tarjeta de residencia", "permesso di soggiorno", "título de residência", "ikamet", "هوية مقيم", "مقيم", "إقامة", "اقامة", "الإقامة", "вид на жительство"]),
    (Sort::NationalId, &["identity card", "national id", "national identity", "identification card", "id card", "carte nationale d'identité", "carte d'identité", "personalausweis", "documento nacional de identidad", "carta d'identità", "cartão de cidadão", "kimlik kartı", "identiteitskaart", "بطاقة الهوية", "الهوية الوطنية", "هوية وطنية", "بطاقة شخصية", "aadhaar", "आधार", "شناختی کارڈ", "身份证"]),
    (Sort::Certificate, &["certificate", "certificat", "zertifikat", "certificado", "certificato", "sertifika", "diploma", "diplôme", "شهادة", "свидетельство", "диплом", "प्रमाण पत्र"]),
];
const EXPIRES: &[&str] = &[
    "expiry", "expires", "expiration", "exp", "valid until", "valid till", "valid thru", "valid through", "valid to", "date d'expiration", "expire le", "valable jusqu'au",
    "gültig bis", "ablaufdatum", "caducidad", "válido hasta", "valido hasta", "vence", "vencimiento", "scadenza", "scade il", "valido fino al", "validade", "válido até",
    "geldig tot", "son geçerlilik", "geçerlilik tarihi", "الانتهاء", "انتهاء", "الإنتهاء", "صالحة حتى", "صالح حتى", "действителен до", "срок действия", "годен до", "वैधता",
];
const NUMBERS: &[&str] = &[
    "passport no", "passport number", "licence no", "license no", "licence number", "license number", "id number", "id no", "document no", "document number", "card no", "card number",
    "policy no", "policy number", "personal no", "nº", "n°", "no", "number", "numéro", "número", "numero", "nummer", "numarası", "رقم الهوية", "رقم الجواز", "رقم الرخصة", "رقم", "номер", "№", "संख्या",
];
const SURNAMES: &[&str] = &["surname", "last name", "family name", "nom", "apellidos", "apellido", "cognome", "nachname", "apelido", "soyadı", "фамилия"];
const GIVEN: &[&str] = &["given names", "given name", "first name", "first names", "prénoms", "prénom", "prénom(s)", "nombres", "nombre", "nome", "vornamen", "vorname", "adı", "имя"];
const WHOLE: &[&str] = &["full name", "name", "nom complet", "nombre completo", "nome completo", "الاسم", "اسم", "الإسم", "नाम", "نام"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scan {
    pub sort: Option<Sort>,
    pub name: String,
    pub number: String,
    pub expires: Option<NaiveDate>,
    pub unsure: bool,
}

impl Scan {
    pub fn empty(&self) -> bool {
        self.sort.is_none() && self.name.is_empty() && self.number.is_empty() && self.expires.is_none()
    }
}

fn after<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let mut before = ' ';
    for (at, first) in line.char_indices() {
        if !before.is_alphanumeric() {
            let mut rest = line[at..].chars();
            let same = label.chars().all(|wanted| rest.next().is_some_and(|c| c.to_lowercase().eq([wanted])));
            if same && !rest.clone().next().is_some_and(char::is_alphanumeric) {
                return Some(rest.as_str());
            }
        }
        before = first;
    }
    None
}

fn cells(text: &str) -> impl Iterator<Item = &str> {
    let edge = |c: char| c.is_whitespace() || matches!(c, ':' | '.' | '/' | '-' | '|' | ',' | ';' | '#');
    text.split(GAP).map(move |cell| cell.trim_matches(edge)).filter(|cell| !cell.is_empty())
}

fn labelled<T>(lines: &[&str], labels: &[&str], pick: impl Fn(&str, Option<&&str>) -> Option<T>) -> Option<T> {
    labels.iter().find_map(|label| {
        let mut places = lines.iter().enumerate().filter_map(|(at, line)| Some((at, after(line, label)?)));
        places.find_map(|(at, rest)| pick(rest, lines.get(at + 1)))
    })
}

fn latest(text: &str) -> Option<(NaiveDate, bool)> {
    let all = dates::found(text);
    let plain = all.iter().filter(|(_, hijri)| !hijri).max();
    plain.or_else(|| all.iter().max()).copied()
}

fn expiry(lines: &[&str], today: NaiveDate) -> (Option<NaiveDate>, bool) {
    if let Some((date, hijri)) = labelled(lines, EXPIRES, |rest, next| latest(rest).or_else(|| latest(next?))) {
        return (Some(date), hijri);
    }
    let guess = latest(&lines.join("\n")).map(|(date, _)| date).filter(|date| *date > today);
    (guess, true)
}

fn figures(cell: &str) -> Option<String> {
    let mut kept: Vec<&str> = Vec::new();
    for word in cell.split_whitespace() {
        let some = word.chars().any(|c| c.is_ascii_digit());
        let lead = kept.is_empty() && word.chars().count() <= 3 && word.chars().all(|c| c.is_ascii_uppercase());
        if !some && !lead {
            if kept.iter().any(|word| word.chars().any(|c| c.is_ascii_digit())) {
                break;
            }
            kept.clear();
            continue;
        }
        kept.push(word);
    }
    let number = kept.join(" ");
    let digits = number.chars().filter(char::is_ascii_digit).count();
    let clean = number.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '/'));
    (digits >= 4 && number.len() >= 5 && clean && dates::found(&number).is_empty()).then_some(number)
}

fn number(lines: &[&str]) -> (String, bool) {
    let from = |text: &str| cells(text).find_map(figures);
    if let Some(number) = labelled(lines, NUMBERS, |rest, next| from(rest).or_else(|| from(next?))) {
        return (number, false);
    }
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).count();
    let guess = lines.iter().flat_map(|line| cells(line)).filter_map(figures).filter(|number| digits(number) >= 7).max_by_key(|number| digits(number));
    (guess.unwrap_or_default(), true)
}

fn called(cell: &str) -> Option<String> {
    let labels = [SURNAMES, GIVEN, WHOLE].concat();
    let own = labels.iter().any(|label| after(cell, label).is_some());
    let letters = cell.chars().filter(|c| c.is_alphabetic()).count();
    let clean = cell.chars().all(|c| c.is_alphabetic() || c.is_whitespace() || matches!(c, '-' | '\'' | '.' | ',' | '’'));
    (!own && clean && (2..=80).contains(&letters)).then(|| cell.to_string())
}

fn name(lines: &[&str], known: &[String]) -> String {
    if let Some(name) = names::on(&lines.join("\n"), known) {
        return name;
    }
    let from = |text: &str| cells(text).find_map(called);
    let value = |labels: &[&str]| labelled(lines, labels, |rest, next| from(rest).or_else(|| from(next?)));
    match (value(GIVEN), value(SURNAMES)) {
        (Some(given), Some(surname)) if given != surname => format!("{given} {surname}"),
        _ => value(WHOLE).unwrap_or_default(),
    }
}

pub fn understood(text: &str, known: &[String], today: NaiveDate) -> Scan {
    let text = plain_digits(text);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let sort = KINDS.iter().find(|(_, words)| words.iter().any(|word| lines.iter().any(|line| after(line, word).is_some()))).map(|(sort, _)| *sort);
    if let Some(zone) = zone::read(&text, today) {
        let card = sort.filter(|sort| *sort != Sort::Passport).unwrap_or(Sort::NationalId);
        let expires = zone.expires.or_else(|| expiry(&lines, today).0);
        return Scan { sort: zone.sort.or(Some(card)), expires, ..zone };
    }
    let ((expires, vague), (number, guessed)) = (expiry(&lines, today), number(&lines));
    Scan {
        sort,
        name: name(&lines, known),
        unsure: vague && expires.is_some() || guessed && !number.is_empty(),
        number,
        expires,
    }
}

fn words(bytes: &[u8]) -> String {
    if !is_pdf(bytes) {
        return scans::words(bytes).unwrap_or_default();
    }
    let typed = crate::documents::pdf_text(bytes, READ).unwrap_or_default();
    if typed.chars().filter(|c| c.is_alphanumeric()).count() >= TYPED {
        return typed;
    }
    let sides = scans::pages(bytes, SIDES).unwrap_or_default();
    sides.iter().map(|side| scans::words(side).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

pub fn read(bytes: &[u8], known: &[String]) -> Scan {
    understood(&words(bytes), known, chrono::Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(y, m, d)
    }

    fn seen(text: &str) -> Scan {
        let known = ["Sara Khan", "سارة خان"].map(String::from);
        understood(text, &known, day(2026, 12, 30).unwrap())
    }

    #[test]
    fn cards_of_many_countries_are_read() {
        type Row = (&'static str, Sort, &'static str, &'static str, Option<NaiveDate>);
        let rows: [Row; 8] = [
            ("DRIVING LICENCE\nName  Omar Haddad\nLicence No  D 0000 111 Class B\nIssued 14/03/2021\nValid until 14/03/2031", Sort::Licence, "Omar Haddad", "D 0000 111", day(2031, 3, 14)),
            ("Date of issue  Date of expiry\n01 JAN 2021  01 JAN 2031\nPASSPORT\nPassport No.\nX0000000\nSurname\nROSSI\nGiven names\nANNA MARIA", Sort::Passport, "ANNA MARIA ROSSI", "X0000000", day(2031, 1, 1)),
            ("هوية مقيم\nالاسم  سارة خان\nرقم الهوية ٠٠٠٠١١١١٢٢\nتاريخ الانتهاء ٢٠٢٨/٠٤/٠٩", Sort::ResidentId, "سارة خان", "0000111122", day(2028, 4, 9)),
            ("RÉPUBLIQUE FRANÇAISE\nPERMIS DE CONDUIRE\nNom : MARTIN\nPrénom : Léa\nN° 00AA11111\nExpire le 02.05.2033", Sort::Licence, "Léa MARTIN", "00AA11111", day(2033, 5, 2)),
            ("PERSONALAUSWEIS\nNachname MUSTER\nVorname ERIKA\nNummer L00000000\nGültig bis 31.10.2029", Sort::NationalId, "ERIKA MUSTER", "L00000000", day(2029, 10, 31)),
            ("PATENTE DI GUIDA\nCognome VERDI\nNome LUCA\nNumero U1000000A\nScadenza 08/09/2030", Sort::Licence, "LUCA VERDI", "U1000000A", day(2030, 9, 8)),
            ("Health insurance card\nMember: KHAN SARA\nPolicy number 5550-0001-22\nValid thru 30 Jun 2027", Sort::Insurance, "Sara Khan", "5550-0001-22", day(2027, 6, 30)),
            ("Вид на жительство\nНомер 82 0000001\nДействителен до 11.12.2029", Sort::ResidentId, "", "82 0000001", day(2029, 12, 11)),
        ];
        for (text, sort, name, number, expires) in rows {
            let read = seen(text);
            assert_eq!((read.sort, read.name.as_str(), read.number.as_str(), read.expires), (Some(sort), name, number, expires), "{text}");
            assert!(!read.unsure, "{text}");
        }
    }

    #[test]
    fn a_guess_is_said_to_be_one() {
        let read = seen("Library card\n00001234567\n12/06/2020\n12/06/2029");
        assert_eq!((read.number.as_str(), read.expires, read.unsure), ("00001234567", day(2029, 6, 12), true));
        let hijri = seen("إقامة\nرقم 0000111122\nتاريخ الانتهاء ١٤٥٠/٠١/٠١");
        assert!(hijri.unsure && hijri.expires.is_some());
        assert!(seen("").empty());
        assert!(seen("Dear friend, see you at the lake.").empty());
        assert_eq!(seen("Born 01/02/1990").expires, None);
    }
}
