//! Display-only interpretation of provider labels.
use crate::{
    i18n::Lang,
    validation::{is_bidi, is_zero_width},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagCode(&'static str);

impl FlagCode {
    pub fn as_str(&self) -> &'static str {
        self.0
    }
    pub fn name(&self, lang: Lang) -> &'static str {
        PLACES
            .iter()
            .find(|row| row.0 == self.0)
            .map_or(self.0, |row| localized(lang, row.1, row.2))
    }
}
fn localized(lang: Lang, en: &'static str, ru: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Ru => ru,
    }
}
const PLACES: &[(&str, &str, &str)] = &[
    ("EU", "Europe", "Европа"),
    ("FR", "France", "Франция"),
    ("DE", "Germany", "Германия"),
    ("NL", "Netherlands", "Нидерланды"),
    ("PL", "Poland", "Польша"),
    ("GB", "United Kingdom", "Великобритания"),
    ("NG", "Nigeria", "Нигерия"),
    ("RU", "Russia", "Россия"),
    ("ES", "Spain", "Испания"),
    ("CH", "Switzerland", "Швейцария"),
    ("AL", "Albania", "Албания"),
    ("US", "United States", "США"),
    ("JP", "Japan", "Япония"),
    ("SG", "Singapore", "Сингапур"),
    ("TR", "Turkey", "Турция"),
    ("FI", "Finland", "Финляндия"),
    ("SE", "Sweden", "Швеция"),
    ("CA", "Canada", "Канада"),
    ("IN", "India", "Индия"),
    ("NO", "Norway", "Норвегия"),
    ("IT", "Italy", "Италия"),
    ("HK", "Hong Kong", "Гонконг"),
    ("AE", "UAE", "ОАЭ"),
    ("MD", "Moldova", "Молдова"),
    ("BR", "Brazil", "Бразилия"),
    ("KZ", "Kazakhstan", "Казахстан"),
    ("LT", "Lithuania", "Литва"),
    ("EG", "Egypt", "Египет"),
    ("LV", "Latvia", "Латвия"),
    ("EE", "Estonia", "Эстония"),
    ("BY", "Belarus", "Беларусь"),
    ("UA", "Ukraine", "Украина"),
    ("GE", "Georgia", "Грузия"),
    ("AM", "Armenia", "Армения"),
    ("AZ", "Azerbaijan", "Азербайджан"),
    ("UZ", "Uzbekistan", "Узбекистан"),
    ("AT", "Austria", "Австрия"),
    ("BE", "Belgium", "Бельгия"),
    ("BG", "Bulgaria", "Болгария"),
    ("CZ", "Czechia", "Чехия"),
    ("DK", "Denmark", "Дания"),
    ("GR", "Greece", "Греция"),
    ("HU", "Hungary", "Венгрия"),
    ("IE", "Ireland", "Ирландия"),
    ("IL", "Israel", "Израиль"),
    ("PT", "Portugal", "Португалия"),
    ("RO", "Romania", "Румыния"),
    ("RS", "Serbia", "Сербия"),
    ("SK", "Slovakia", "Словакия"),
    ("SI", "Slovenia", "Словения"),
    ("HR", "Croatia", "Хорватия"),
    ("LU", "Luxembourg", "Люксембург"),
    ("IS", "Iceland", "Исландия"),
    ("CY", "Cyprus", "Кипр"),
    ("MT", "Malta", "Мальта"),
    ("KR", "South Korea", "Южная Корея"),
    ("TW", "Taiwan", "Тайвань"),
    ("AU", "Australia", "Австралия"),
    ("NZ", "New Zealand", "Новая Зеландия"),
    ("TH", "Thailand", "Таиланд"),
    ("VN", "Vietnam", "Вьетнам"),
    ("ID", "Indonesia", "Индонезия"),
    ("MY", "Malaysia", "Малайзия"),
    ("PH", "Philippines", "Филиппины"),
    ("MX", "Mexico", "Мексика"),
    ("AR", "Argentina", "Аргентина"),
    ("CL", "Chile", "Чили"),
    ("CO", "Colombia", "Колумбия"),
    ("ZA", "South Africa", "Южная Африка"),
    ("SA", "Saudi Arabia", "Саудовская Аравия"),
    ("QA", "Qatar", "Катар"),
    ("PK", "Pakistan", "Пакистан"),
    ("BD", "Bangladesh", "Бангладеш"),
];
fn code(text: &str) -> Option<FlagCode> {
    let text = if text.eq_ignore_ascii_case("UK") {
        "GB"
    } else {
        text
    };
    PLACES
        .iter()
        .find(|row| row.0.eq_ignore_ascii_case(text))
        .map(|row| FlagCode(row.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryIcon {
    Globe,
    Bypass,
    Gaming,
    Video,
    Rocket,
    Bolt,
    Ai,
}
impl CategoryIcon {
    pub fn name(self, lang: Lang) -> &'static str {
        let (en, ru) = match self {
            Self::Globe => ("Auto", "Авто"),
            Self::Bypass => ("Bypass", "Обход"),
            Self::Gaming => ("Gaming", "Игровой"),
            Self::Video => ("Video", "Видео"),
            Self::Rocket => ("Optimal", "Оптимальная"),
            Self::Bolt => ("Lightning", "Молния"),
            Self::Ai => ("AI", "AI"),
        };
        localized(lang, en, ru)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    Optimal,
    Bypass,
    Wl,
    Gaming,
    FourK,
    YouTube,
    Streaming,
    Ai,
    Ultra,
    Vip,
    Premium,
    Fast,
    Relay,
    Bridge,
    Speed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerTag {
    pub kind: TagKind,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceSource {
    EmojiFlag,
    CountryName,
    AsciiCode,
    CityHint,
    CategoryEmoji,
    Chain,
    MeasuredConflict,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub source: EvidenceSource,
    pub code: Option<FlagCode>,
}

/// Display hints derived from a provider label.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerLabel {
    pub declared_region: Option<FlagCode>,
    pub declared_country: Option<FlagCode>,
    pub measured_country: Option<FlagCode>,
    pub city: Option<String>,
    /// Original spelling, including leading zeroes, prefixes and ranges.
    pub node_number: Option<String>,
    pub short_label: String,
    pub category_icon: Option<CategoryIcon>,
    pub tags: Vec<ServerTag>,
    pub multiplier_text: Option<String>,
    pub evidence: Vec<Evidence>,
    pub conflict: bool,
    pub conflicting_countries: Option<[FlagCode; 2]>,
    pub measured_conflict: bool,
    pub chain_hint: Option<Vec<FlagCode>>,
    pub raw_safe: String,
    pub search_keys: Vec<String>,
}

const BARRIER: char = '\u{fffd}';
/// Maximum number of input bytes inspected for display.
pub const MAX_LABEL_BYTES: usize = 16 * 1024;

fn sanitize(raw: &str) -> String {
    let end = raw.floor_char_boundary(MAX_LABEL_BYTES.min(raw.len()));
    let truncated = end < raw.len();
    let raw = &raw[..end];
    let mut chars = raw.chars().peekable();
    let mut safe = String::new();
    while let Some(c) = chars.next() {
        let escape = match c {
            '\u{1b}' => match chars.peek() {
                Some('[' | ']' | 'P' | 'X' | '^' | '_') => chars.next(),
                Some('\u{20}'..='\u{2f}') => {
                    while chars
                        .next_if(|c| matches!(c, '\u{20}'..='\u{2f}'))
                        .is_some()
                    {}
                    chars.next_if(|c| matches!(c, '\u{30}'..='\u{7e}'));
                    None
                }
                _ => None,
            },
            '\u{9b}' => Some('['),
            '\u{9d}' | '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => Some(']'),
            _ => None,
        };
        match escape {
            Some('[') => {
                while chars
                    .next_if(|c| matches!(c, '\u{20}'..='\u{3f}'))
                    .is_some()
                {}
                chars.next_if(|c| matches!(c, '\u{40}'..='\u{7e}'));
            }
            Some(_) => {
                while let Some(next) = chars.next() {
                    if matches!(next, '\u{7}' | '\u{9c}')
                        || (next == '\u{1b}' && chars.next_if_eq(&'\\').is_some())
                    {
                        break;
                    }
                }
            }
            None => {}
        }
        if c.is_control()
            || is_bidi(c)
            || is_zero_width(c)
            || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{180e}' | '\u{2028}' | '\u{2029}' |
            '\u{2061}'..='\u{206f}' | '\u{e0000}'..='\u{e007f}')
        {
            if !safe.ends_with(BARRIER) {
                safe.push(BARRIER);
            }
        } else {
            safe.push(c);
        }
    }
    if truncated && !safe.ends_with(BARRIER) {
        safe.push(BARRIER);
    }
    safe.trim().to_owned()
}

fn regional(c: char) -> bool {
    matches!(c, '🇦'..='🇿')
}
fn pictogram(c: char) -> bool {
    matches!(c, '\u{1f300}'..='\u{1faff}' | '⚡')
}
fn flag(token: &str) -> Option<FlagCode> {
    let mut chars = token.trim_end_matches('\u{fe0f}').chars();
    let (a, b) = (chars.next()?, chars.next()?);
    if !regional(a) || !regional(b) || chars.next().is_some() {
        return None;
    }
    let bytes = [
        b'A' + (a as u32 - '🇦' as u32) as u8,
        b'A' + (b as u32 - '🇦' as u32) as u8,
    ];
    code(std::str::from_utf8(&bytes).ok()?)
}
fn category(token: &str, media: bool) -> Option<CategoryIcon> {
    use CategoryIcon::*;
    Some(match token.trim_end_matches('\u{fe0f}') {
        "🌐" => Globe,
        "🏳" => Bypass,
        "🎮" => Gaming,
        "📺" | "🎬" | "📹" => Video,
        "🎁" if media => Video,
        "🚀" => Rocket,
        "⚡" => Bolt,
        "🤖" => Ai,
        _ => return None,
    })
}
fn tag(token: &str) -> Option<TagKind> {
    use TagKind::*;
    Some(match token {
        "оптимальная" => Optimal,
        "обход" | "bypass" => Bypass,
        "wl" => Wl,
        "игровой" | "gaming" => Gaming,
        "4k" => FourK,
        "youtube" => YouTube,
        "streaming" => Streaming,
        "ai" => Ai,
        "ultra" => Ultra,
        "vip" => Vip,
        "premium" => Premium,
        "fast" => Fast,
        "relay" => Relay,
        "bridge" => Bridge,
        _ if token.strip_suffix("gbps").is_some_and(digits) => Speed,
        _ => return None,
    })
}
fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn multiplier(text: &str) -> bool {
    let Some(value) = text
        .strip_prefix(['x', 'X', '×'])
        .or_else(|| text.strip_suffix(['x', 'X', '×']))
    else {
        return false;
    };
    (digits(value)
        || value
            .split_once(['.', ','])
            .is_some_and(|(a, b)| digits(a) && digits(b)))
        && value
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(|n| n.is_finite() && n > 0.0)
}

fn node(text: &str) -> bool {
    if let Some(number) = text.strip_prefix(['#', '№']) {
        return digits(number);
    }
    let short = |n: &str| n.len() <= 2 && digits(n);
    short(text)
        || text
            .split_once("..")
            .is_some_and(|(a, b)| short(a) && short(b))
}

fn delimiter(c: char) -> bool {
    matches!(
        c,
        '[' | ']' | '(' | ')' | '→' | '/' | '|' | '_' | '-' | '—' | '–'
    )
}
fn separator(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| delimiter(c) && c.len_utf8() == s.len())
}

fn tokens(safe: &str) -> Vec<&str> {
    let mut result = Vec::new();
    for word in safe.split_whitespace() {
        let inner = word.trim_matches(['[', ']', '(', ')']);
        // Keep endpoints and tainted chunks opaque, including their punctuation.
        if word.contains([BARRIER, ':', '@', '\\', '?', '='])
            || (word.contains('.') && !multiplier(inner) && !node(inner.trim_end_matches(',')))
        {
            result.push(word);
            continue;
        }
        let mut start = 0;
        let mut previous = None;
        for (index, c) in word.char_indices() {
            if delimiter(c) {
                if index > start {
                    result.push(&word[start..index]);
                }
                start = index + c.len_utf8();
                result.push(&word[index..start]);
                previous = None;
                continue;
            }
            // An adjacent letter or digit can delimit an emoji, but modifiers
            // and contiguous regional indicators stay in the same token.
            if previous.is_some_and(|prior: char| {
                (prior.is_alphanumeric() && (pictogram(c) || regional(c)))
                    || (c.is_alphanumeric()
                        && (pictogram(prior)
                            || regional(prior)
                            || prior == '\u{fe0f}'
                                && word[start..index]
                                    .starts_with(|head| pictogram(head) || regional(head))))
            }) {
                result.push(&word[start..index]);
                start = index;
            }
            previous = Some(c);
        }
        if start < word.len() {
            result.push(&word[start..]);
        }
    }
    result
}

fn place(
    word: &str,
    lower: &str,
    next: &str,
    code_position: bool,
) -> Option<(FlagCode, EvidenceSource, usize)> {
    use EvidenceSource::*;
    if let Some(flag) = flag(word) {
        return Some((flag, EmojiFlag, 1));
    }
    match (lower, next) {
        ("united", "kingdom") => return Some((FlagCode("GB"), CountryName, 2)),
        ("united", "states") => return Some((FlagCode("US"), CountryName, 2)),
        ("hong", "kong") => return Some((FlagCode("HK"), CountryName, 2)),
        ("south", "korea") | ("южная", "корея") => {
            return Some((FlagCode("KR"), CountryName, 2));
        }
        ("new", "zealand") | ("новая", "зеландия") => {
            return Some((FlagCode("NZ"), CountryName, 2));
        }
        ("south", "africa") | ("южная", "африка") => {
            return Some((FlagCode("ZA"), CountryName, 2));
        }
        ("saudi", "arabia") | ("саудовская", "аравия") => {
            return Some((FlagCode("SA"), CountryName, 2));
        }
        ("czech", "republic") | ("чешская", "республика") => {
            return Some((FlagCode("CZ"), CountryName, 2));
        }
        _ => {}
    }
    match lower {
        "еу" | "ес" => return Some((FlagCode("EU"), CountryName, 1)),
        "frantsiya" => return Some((FlagCode("FR"), CountryName, 1)),
        "uae" | "оаэ" | "emirates" | "эмираты" => {
            return Some((FlagCode("AE"), CountryName, 1));
        }
        "hongkong" | "гонконг" | "гонконга" => {
            return Some((FlagCode("HK"), CountryName, 1));
        }
        "moldavia" | "молдавия" => return Some((FlagCode("MD"), CountryName, 1)),
        "brasil" => return Some((FlagCode("BR"), CountryName, 1)),
        "belorussia" | "белоруссия" => return Some((FlagCode("BY"), CountryName, 1)),
        "czech" | "chechia" => return Some((FlagCode("CZ"), CountryName, 1)),
        "korea" | "корея" => return Some((FlagCode("KR"), CountryName, 1)),
        "türkiye" | "turkiye" => return Some((FlagCode("TR"), CountryName, 1)),
        _ => {}
    }
    for &(id, en, ru) in PLACES {
        if lower.eq_ignore_ascii_case(en) || lower == ru.to_lowercase() {
            return Some((FlagCode(id), CountryName, 1));
        }
        if (word == id || word == "UK" && id == "GB")
            && (code_position
                || !matches!(
                    id,
                    "IN" | "NO" | "IT" | "US" | "AT" | "AM" | "BE" | "BY" | "ID" | "IS" | "MY"
                ))
        {
            return Some((FlagCode(id), AsciiCode, 1));
        }
    }
    None
}

fn colon_route_countries(word: &str) -> Option<(FlagCode, Vec<FlagCode>)> {
    let inner = word.trim_matches(['[', ']', '(', ')']);
    if !inner.contains(':')
        || inner.contains([BARRIER, '.', '@', '/', '\\', '?', '='])
        || inner.contains("::")
    {
        return None;
    }
    let parts: Vec<_> = inner.split(':').collect();
    if parts.len() < 2
        || parts.iter().any(|p| {
            p.is_empty()
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        || (parts.len() == 2 && digits(parts[1]))
        || (parts.len() == 6
            && parts
                .iter()
                .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit())))
    {
        return None;
    }
    let countries: Vec<_> = parts
        .iter()
        .filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_uppercase()))
        .filter_map(|p| code(p))
        .collect();
    let exit = *countries.last()?;
    Some((exit, countries))
}

fn city(word: &str) -> Option<(FlagCode, &'static str, &'static str)> {
    Some(match word {
        "paris" | "париж" | "parizh" => (FlagCode("FR"), "Paris", "Париж"),
        "frankfurt" | "франкфурт" => (FlagCode("DE"), "Frankfurt", "Франкфурт"),
        "moscow" | "москва" | "moskva" => (FlagCode("RU"), "Moscow", "Москва"),
        "london" | "лондон" => (FlagCode("GB"), "London", "Лондон"),
        _ => return None,
    })
}

/// Configuration names describe routing choices, not just individual nodes.
pub(crate) fn configuration_label(raw: &str, lang: Lang, country: &str) -> ServerLabel {
    let mut label = parse_server_label_with_measurement(raw, lang, Some(country));
    let name = label
        .raw_safe
        .replace(|c: char| regional(c) || matches!(c, '⬇' | '\u{fe0f}'), "");
    let title = name
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !title.is_empty() {
        label.short_label = title;
    } else if label.raw_safe.is_empty() {
        label.short_label = lang.t("Конфигурация Xray", "Xray configuration").to_owned();
    }
    if label.short_label.to_lowercase().contains("обход") {
        label.category_icon = Some(CategoryIcon::Bypass);
    }
    label.tags.clear();
    label.multiplier_text = None;
    label.search_keys.push(label.short_label.to_lowercase());
    label
}

/// Parse provider text in isolation. All geography and tags are display hints.
pub fn parse_server_label(raw: &str, lang: Lang) -> ServerLabel {
    parse_server_label_with_measurement(raw, lang, None)
}

/// Attach a separate measured exit code without changing declared geography.
pub fn parse_server_label_with_measurement(
    raw: &str,
    lang: Lang,
    measured_country: Option<&str>,
) -> ServerLabel {
    let raw_safe = sanitize(raw);
    let words = tokens(&raw_safe);
    let lower: Vec<_> = words.iter().map(|word| word.to_lowercase()).collect();
    let media = lower
        .iter()
        .any(|word| matches!(word.as_str(), "youtube" | "4k" | "streaming"));
    let last = words.iter().rposition(|word| !separator(word));
    let mut label = ServerLabel::default();
    let mut remainder = Vec::new();
    let mut chain = Vec::new();
    let mut chain_count = 0;
    let mut city_country = None;
    let mut city_ambiguous = false;
    let mut index = 0;
    while let Some(&word) = words.get(index) {
        let folded = lower[index].as_str();
        let next = |offset: usize| lower.get(index + offset).map_or("", String::as_str);
        let previous = index.checked_sub(1).map_or("", |i| words[i]);
        let mut count = 1;
        if let Some((country, source, width)) = place(
            word,
            folded,
            next(1),
            index == 0 || matches!(previous, "[" | "("),
        ) {
            count = width;
            label.evidence.push(Evidence {
                source,
                code: Some(country),
            });
            let incoming = previous == "→" && index >= 2 && flag(words[index - 2]).is_some();
            let outgoing = next(1) == "→" && flag(next(2)).is_some();
            if source == EvidenceSource::EmojiFlag && (incoming || outgoing) {
                if !incoming {
                    chain_count += 1;
                }
                chain.push(country);
            } else if country.0 == "EU" {
                label.declared_region = Some(country);
            } else if let Some(first) = label.declared_country {
                if first != country {
                    label.conflicting_countries.get_or_insert([first, country]);
                }
            } else {
                label.declared_country = Some(country);
            }
        } else if let Some((exit, codes)) = colon_route_countries(word) {
            for c in codes {
                label.evidence.push(Evidence {
                    source: EvidenceSource::AsciiCode,
                    code: Some(c),
                });
            }
            if exit.0 == "EU" {
                label.declared_region = Some(exit);
            } else if let Some(first) = label.declared_country {
                if first != exit {
                    label.conflicting_countries.get_or_insert([first, exit]);
                }
            } else {
                label.declared_country = Some(exit);
            }
            remainder.push(word);
        } else if let Some((country, en, ru)) = city(folded) {
            city_ambiguous |= city_country.is_some_and(|first| first != country);
            city_country = Some(country);
            let name = localized(lang, en, ru);
            label.city.get_or_insert_with(|| name.into());
            label.evidence.push(Evidence {
                source: EvidenceSource::CityHint,
                code: Some(country),
            });
            remainder.push(name);
            label
                .search_keys
                .extend([en.to_lowercase(), ru.to_lowercase()]);
        } else if let Some(icon) = category(word, media) {
            label.category_icon.get_or_insert(icon);
            label.evidence.push(Evidence {
                source: EvidenceSource::CategoryEmoji,
                code: None,
            });
        } else if let Some(kind) = tag(folded) {
            count = match (kind, next(1), next(2), next(3)) {
                (TagKind::YouTube, "4k", "без", "рекламы") => {
                    label.tags.push(ServerTag {
                        kind: TagKind::FourK,
                        text: words[index + 1].into(),
                    });
                    4
                }
                (TagKind::YouTube, "без", "рекламы", _)
                | (TagKind::Bypass, "белых", "списков", _) => 3,
                _ => 1,
            };
            label.tags.push(ServerTag {
                kind,
                text: words[index..index + count].join(" "),
            });
        } else if multiplier(word)
            && !matches!(previous, "-" | "/")
            && label.multiplier_text.is_none()
        {
            label.multiplier_text = Some(word.into());
        } else if node(word.trim_end_matches(','))
            && (word.starts_with(['#', '№'])
                || Some(index) == last
                || matches!(previous, "[" | "-" | "Auto" | "Авто")
                || next(1) == "]"
                || word.contains(".."))
        {
            while words
                .get(index + count - 1)
                .is_some_and(|word| word.ends_with(','))
                && words
                    .get(index + count)
                    .is_some_and(|word| node(word.trim_end_matches(',')))
            {
                count += 1;
            }
            if label.node_number.is_none() {
                label.node_number = Some(words[index..index + count].join(" "));
            }
            remainder.extend_from_slice(&words[index..index + count]);
        } else if !separator(word) && !word.chars().any(|c| regional(c) || pictogram(c)) {
            remainder.push(word);
        }
        index += count;
    }

    if chain_count == 1 {
        label.evidence.push(Evidence {
            source: EvidenceSource::Chain,
            code: None,
        });
        label.chain_hint = Some(chain);
    }
    label.conflict = label.conflicting_countries.is_some();
    if label.conflict {
        label.declared_country = None;
    } else if label.declared_country.is_none() && chain_count == 0 && !city_ambiguous {
        label.declared_country = city_country;
    }
    label.measured_country = measured_country
        .and_then(code)
        .filter(|country| country.0 != "EU");
    label.measured_conflict = matches!((label.declared_country,label.measured_country),
        (Some(declared),Some(measured)) if declared != measured);
    if label.measured_conflict {
        label.evidence.push(Evidence {
            source: EvidenceSource::MeasuredConflict,
            code: label.measured_country,
        });
    }
    let prefix = if remainder.is_empty()
        || label
            .node_number
            .as_deref()
            .is_some_and(|number| remainder.join(" ") == number)
    {
        label
            .declared_country
            .or(label.declared_region)
            .map(|country| country.name(lang))
            .or_else(|| label.category_icon.map(|icon| icon.name(lang)))
            .or_else(|| label.tags.first().map(|tag| tag.text.as_str()))
    } else {
        None
    };
    label.short_label = prefix
        .into_iter()
        .chain(remainder)
        .collect::<Vec<_>>()
        .join(" ");
    if label.short_label.is_empty() {
        label.short_label = localized(lang, "Server", "Сервер").into();
    }

    label.search_keys.push(raw_safe.to_lowercase());
    label.search_keys.push(label.short_label.to_lowercase());
    for country in label.evidence.iter().filter_map(|item| item.code) {
        label.search_keys.extend([
            country.0.to_lowercase(),
            country.name(Lang::Ru).to_lowercase(),
            country.name(Lang::En).to_lowercase(),
        ]);
    }
    label.raw_safe = raw_safe;
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_names_keep_provider_segments() {
        for (raw, title) in [
            (
                "🇪🇺 Авто зарубежный | Самый быстрый",
                "Авто зарубежный · Самый быстрый",
            ),
            ("🇪🇺 Wi-Fi | Зарубежный | Авто", "Wi-Fi · Зарубежный · Авто"),
        ] {
            let label = configuration_label(raw, Lang::Ru, "");
            assert_eq!(label.short_label, title);
            assert_eq!(label.declared_region, Some(FlagCode("EU")));
            assert_eq!(label.raw_safe, raw);
            assert!(label.search_keys.contains(&title.to_lowercase()));
        }
        let hub = configuration_label("HUB:BG:MSK:1:DE", Lang::Ru, "");
        assert_eq!(hub.short_label, "HUB:BG:MSK:1:DE");
        assert_eq!(hub.declared_country, Some(FlagCode("DE")));
        assert!(!hub.conflict);
        assert_eq!(hub.category_icon, None);
        for (raw, expected) in [
            ("HUB:BG:MSK:1:SG", "SG"),
            ("HUB:BG:MSK:1:LT", "LT"),
            ("HUB:BG:MSK:1:KZ", "KZ"),
            ("HUB:BG:MSK:1:IN", "IN"),
            ("HUB:BG:MSK:1:EG", "EG"),
            ("HUB:BG:MSK:1:SE", "SE"),
            ("HUB:BG:MSK:1:TR", "TR"),
            ("HUB:TW:MSK:1:GB", "GB"),
        ] {
            let parsed = parse_server_label(raw, Lang::Ru);
            assert_eq!(parsed.declared_country, Some(FlagCode(expected)), "{raw}");
            assert!(!parsed.conflict, "{raw}");
            assert_eq!(parsed.short_label, raw);
        }
        assert!(
            parse_server_label("00:1A:DE:AD:BE:EF", Lang::Ru)
                .declared_country
                .is_none()
        );
    }

    fn parse(raw: &str) -> ServerLabel {
        parse_server_label(raw, Lang::Ru)
    }

    fn assert_location(label: &ServerLabel, expected: &str) {
        assert_eq!(
            label
                .declared_country
                .or(label.declared_region)
                .map(|flag| flag.0),
            Some(expected)
        );
        assert!(!label.conflict);
    }

    #[test]
    fn durev_categories_and_nodes() {
        use CategoryIcon::*;
        use TagKind as Tag;
        for (raw, flag, icon, tag, node) in [
            (
                "Auto 🇪🇺 → [🚀 Оптимальная]",
                "EU",
                Rocket,
                Tag::Optimal,
                None,
            ),
            (
                "Auto 2..3, 5..8 🇪🇺 → [🚀 Оптимальная]",
                "EU",
                Rocket,
                Tag::Optimal,
                Some("2..3, 5..8"),
            ),
            (
                "Auto 4 🇩🇪 → [🚀 Оптимальная]",
                "DE",
                Rocket,
                Tag::Optimal,
                Some("4"),
            ),
            (
                "Albania 🇦🇱 → [📺 YouTube без рекламы]",
                "AL",
                Video,
                Tag::YouTube,
                None,
            ),
            (
                "Albania 🇦🇱 → [🎁 YouTube без рекламы]",
                "AL",
                Video,
                Tag::YouTube,
                None,
            ),
            (
                "Albania 🇦🇱 → [📺/🎁 YouTube без рекламы]",
                "AL",
                Video,
                Tag::YouTube,
                None,
            ),
            ("🇪🇺 🤖 AI", "EU", Ai, Tag::Ai, None),
            ("🇩🇪 ⚡ ULTRA", "DE", Bolt, Tag::Ultra, None),
            ("🇫🇷 ⚡ ULTRA → [2]", "FR", Bolt, Tag::Ultra, Some("2")),
            ("🇩🇪 ⚡ ULTRA → [3]", "DE", Bolt, Tag::Ultra, Some("3")),
            ("🇵🇱 ⚡ ULTRA → [4..5]", "PL", Bolt, Tag::Ultra, Some("4..5")),
            ("🇫🇷 ⚡ ULTRA → [6]", "FR", Bolt, Tag::Ultra, Some("6")),
        ] {
            let label = parse(raw);
            assert_location(&label, flag);
            assert_eq!(label.category_icon, Some(icon), "{raw}");
            assert_eq!(label.node_number.as_deref(), node, "{raw}");
            assert!(label.tags.iter().any(|entry| entry.kind == tag), "{raw}");
            assert!(!label.short_label.contains(['[', ']', '→']), "{raw}");
        }
    }

    #[test]
    fn provider_country_names_are_localized_once() {
        for (raw, code, ru) in [
            ("France 🇫🇷", "FR", "Франция"),
            ("Germany 🇩🇪", "DE", "Германия"),
            ("Poland 🇵🇱", "PL", "Польша"),
            ("United Kingdom 🇬🇧", "GB", "Великобритания"),
            ("Nigeria 🇳🇬", "NG", "Нигерия"),
            ("🇷🇺 Россия", "RU", "Россия"),
            ("🇩🇪 Германия", "DE", "Германия"),
            ("🇪🇸 Испания", "ES", "Испания"),
            ("🇨🇭 Швейцария", "CH", "Швейцария"),
        ] {
            let label = parse(raw);
            assert_location(&label, code);
            assert_eq!(label.short_label, ru);
            assert_eq!(label.raw_safe, raw);
        }
        assert_eq!(parse_server_label("🇫🇷", Lang::En).short_label, "France");
    }

    #[test]
    fn monkvpn_categories() {
        use CategoryIcon::*;
        for (raw, icon, node) in [
            ("🌐 Авто", Globe, None),
            ("🏳️ Обход белых списков №1", Bypass, Some("№1")),
            ("🎮 Игровой [Supercell №1]", Gaming, Some("№1")),
        ] {
            let label = parse(raw);
            assert_eq!(label.category_icon, Some(icon));
            assert_eq!(label.node_number.as_deref(), node);
            assert!(label.declared_country.is_none());
        }
        assert_eq!(
            parse("🎮 Игровой [Supercell №1]").short_label,
            "Supercell №1"
        );
        for symbol in ["📺", "🎬", "📹", "🎁"] {
            let label = parse(&format!("{symbol} Youtube 4K без рекламы"));
            assert_eq!(label.category_icon, Some(Video));
            assert!(label.tags.iter().any(|tag| tag.kind == TagKind::FourK));
            assert!(
                label
                    .tags
                    .iter()
                    .any(|tag| tag.text == "Youtube 4K без рекламы")
            );
        }
    }

    #[test]
    fn roadmap_places_tags_and_search() {
        let label = parse("🇪🇺 EU / 🇫🇷 Paris 02 VIP ×2");
        assert_location(&label, "FR");
        assert_eq!(label.declared_region, Some(FlagCode("EU")));
        assert_eq!(label.short_label, "Париж 02");
        assert_eq!(label.multiplier_text.as_deref(), Some("×2"));
        assert!(label.search_keys.iter().any(|key| key == "paris"));
        let region = parse("ЕУ — Обход WL #1");
        assert_location(&region, "EU");
        assert!(region.declared_country.is_none());
        assert_eq!(region.node_number.as_deref(), Some("#1"));
        assert_eq!(region.tags.len(), 2);

        for (raw, flag, display, tag, multiplier) in [
            (
                "[FR] Франция / Париж Premium 0.5x",
                "FR",
                "Париж",
                TagKind::Premium,
                Some("0.5x"),
            ),
            (
                "DE_Frankfurt-02 Gaming 10Gbps",
                "DE",
                "Франкфурт 02",
                TagKind::Speed,
                None,
            ),
            ("RU Москва Fast", "RU", "Москва", TagKind::Fast, None),
            (
                "GB London Streaming",
                "GB",
                "Лондон",
                TagKind::Streaming,
                None,
            ),
            ("Moskva Relay", "RU", "Москва", TagKind::Relay, None),
        ] {
            let label = parse(raw);
            assert_location(&label, flag);
            assert_eq!(label.short_label, display);
            assert_eq!(label.multiplier_text.as_deref(), multiplier);
            assert!(label.tags.iter().any(|entry| entry.kind == tag));
        }
        assert_eq!(
            parse("NL Нидерланды 1.5x").multiplier_text.as_deref(),
            Some("1.5x")
        );
        assert_eq!(
            parse("Moskva Relay").evidence[0].source,
            EvidenceSource::CityHint
        );
        assert_location(&parse("PRO RUSSIA BONUS TRUST"), "RU");
        let ru = parse("Paris 02");
        let en = parse_server_label("Paris 02", Lang::En);
        assert_eq!(ru.evidence, en.evidence);
        assert_eq!(ru.raw_safe, en.raw_safe);
        assert_eq!(ru.short_label, "Париж 02");
        assert_eq!(en.short_label, "Paris 02");
    }

    #[test]
    fn flags_conflicts_chains_and_measurements() {
        let flags = [
            ("🇺🇸", "US"),
            ("🇯🇵", "JP"),
            ("🇸🇬", "SG"),
            ("🇹🇷", "TR"),
            ("🇵🇱", "PL"),
            ("🇫🇮", "FI"),
            ("🇸🇪", "SE"),
            ("🇨🇭", "CH"),
            ("🇨🇦", "CA"),
        ];
        for (raw, code) in flags {
            assert_location(&parse(raw), code);
        }
        assert!(parse("🇺🇸 🇯🇵 🇸🇬 🇹🇷 🇵🇱 🇫🇮 🇸🇪 🇨🇭 🇨🇦").conflict);
        let conflict = parse("🇫🇷 Германия");
        assert!(conflict.conflict && conflict.declared_country.is_none());
        assert_eq!(
            conflict.conflicting_countries,
            Some([FlagCode("FR"), FlagCode("DE")])
        );
        let chain = parse("🇳🇱 → 🇩🇪 Bridge");
        assert!(!chain.conflict && chain.declared_country.is_none());
        assert_eq!(chain.chain_hint, Some(vec![FlagCode("NL"), FlagCode("DE")]));
        let measured = parse_server_label_with_measurement("🇫🇷", Lang::Ru, Some("NL"));
        assert_location(&measured, "FR");
        assert_eq!(measured.measured_country, Some(FlagCode("NL")));
        assert!(measured.measured_conflict);
    }

    #[test]
    fn trust_boundary_and_fallbacks() {
        for raw in [
            "in us now",
            "vless-fr.example.org:443",
            "VІP",
            "F\u{200b}R",
            "V\u{202e}IP",
            "\u{1b}[31mVIP",
            "\u{202e}DE",
            "\u{1b}]0;FR\u{7}VIP",
            "\u{9b}31mVIP",
            "🇩",
            "🇩🇪🇺",
            "🇿🇿",
            "🇩🇪\u{200d}🇫🇷",
            "🏳️\u{200d}🌈",
            "\u{feff}FR",
        ] {
            let label = parse(raw);
            assert!(
                label.evidence.is_empty() && label.tags.is_empty(),
                "{raw:?}"
            );
            assert!(
                !label
                    .raw_safe
                    .chars()
                    .any(|c| c.is_control() || is_bidi(c) || is_zero_width(c))
            );
            assert!(!label.short_label.is_empty());
        }
        assert!(
            parse(&format!("FR{}", "\u{301}".repeat(8192)))
                .declared_country
                .is_none()
        );
        assert_eq!(parse("🇩🇪").short_label, "Германия");
        assert_eq!(parse("[] → / - |").short_label, "Сервер");
        assert!(
            parse(&format!("{}VIP", " ".repeat(MAX_LABEL_BYTES - 2)))
                .tags
                .is_empty()
        );
        assert_location(&parse("🇩🇪Germany"), "DE");
        assert_eq!(parse("🏳️Обход").category_icon, Some(CategoryIcon::Bypass));
    }

    #[test]
    fn modifiers_are_standalone() {
        for text in ["×2", "x2", "0.5x", "1.5x", "1,5×"] {
            assert_eq!(parse(text).multiplier_text.as_deref(), Some(text));
        }
        for text in [
            "x0",
            "-1.5x",
            "x1e2",
            "v1.5x",
            "10Gbps",
            "192.0.2.1:443",
            "2026",
        ] {
            let label = parse(text);
            assert!(
                label.multiplier_text.is_none() && label.node_number.is_none(),
                "{text}"
            );
        }
        assert_eq!(parse("Auto 2").node_number.as_deref(), Some("2"));
        assert_eq!(parse("⚡️ ULTRA").category_icon, Some(CategoryIcon::Bolt));
    }
}
