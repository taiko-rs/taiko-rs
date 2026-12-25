pub const UNKNOWN: u8 = 0;
pub const NOT_SUBMITTED: u8 = 1;
pub const PENDING: u8 = 2;
pub const GRAVEYARD: u8 = 3;
pub const RANKED: u8 = 4;
pub const APPROVED: u8 = 5;
pub const QUALIFIED: u8 = 6;
pub const LOVED: u8 = 7;
pub const CUSTOM: u8 = 8;
pub const CUSTOM_APPROVED: u8 = 9;
pub const TJA: u8 = 10;
/// An osu! map loved on the taiko.rs server (distinct from osu!'s `LOVED`).
pub const LOVED_HERE: u8 = 11;

pub fn status_code(name: &str) -> Option<u8> {
    Some(match name {
        "ranked" => RANKED,
        "approved" => APPROVED,
        "qualified" => QUALIFIED,
        "loved" => LOVED,
        "pending" | "wip" => PENDING,
        "graveyard" => GRAVEYARD,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Num {
    Stars,
    Od,
    Hp,
    Bpm,
    Length,
    Played,
    BeatmapId,
    SetId,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Tags,
    Source,
    Creator,
    Artist,
    Title,
    Version,
}

#[derive(Clone, PartialEq, Debug)]
enum Cond {
    Num {
        key: Num,
        op: Op,
        value: f64,
        tolerance: f64,
    },
    Text {
        field: Field,
        negated: bool,
        value: String,
    },
    Status {
        op: Op,
        codes: Vec<u8>,
    },
    Epic {
        negated: bool,
    },
    Unplayed,
    Collection {
        negated: bool,
        name: InCollection,
    },
}

/// Target of a `collection=` filter (`Named` is lowercased).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InCollection {
    Named(String),
    None,
}

/// Filter metadata for a map (`None` where not yet known).
#[derive(Default, Clone, Copy)]
pub struct Facts {
    pub stars: Option<f64>,
    pub length_s: Option<f64>,
    pub bpm: Option<f64>,
    /// Days since last played.
    pub played_days: Option<f64>,
    pub status: u8,
    pub epic: bool,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Query {
    words: Vec<String>,
    conds: Vec<Cond>,
}

fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in s.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn split(token: &str) -> Option<(&str, Op, &str)> {
    let at = token.find(['=', ':', '!', '<', '>'])?;
    let (key, rest) = token.split_at(at);
    let (op, len) = match rest.as_bytes() {
        [b'!', b'=', ..] => (Op::Ne, 2),
        [b'<', b'=', ..] => (Op::Le, 2),
        [b'>', b'=', ..] => (Op::Ge, 2),
        [b'=', b'=', ..] => (Op::Eq, 2),
        [b'<', ..] => (Op::Lt, 1),
        [b'>', ..] => (Op::Gt, 1),
        [b'=' | b':', ..] => (Op::Eq, 1),
        _ => return None,
    };
    Some((key, op, &rest[len..]))
}

fn number(s: &str) -> Option<(f64, f64)> {
    let v: f64 = s.parse().ok().filter(|v: &f64| v.is_finite())?;
    let decimals = s.split_once('.').map(|(_, d)| d.len()).unwrap_or(0) as i32;
    Some((v, 0.5 * 10f64.powi(-decimals)))
}

fn length(s: &str) -> Option<(f64, f64)> {
    if let Some((m, sec)) = s.split_once(':') {
        let (m, sec) = (m.parse::<f64>().ok()?, sec.parse::<f64>().ok()?);
        return Some((m * 60.0 + sec, 0.5));
    }
    if let Some(ms) = s.strip_suffix("ms") {
        let (v, tol) = number(ms)?;
        return Some((v / 1000.0, tol / 1000.0));
    }
    let (mut total, mut tol) = (0.0, 0.5);
    let mut digits = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            digits.push(ch);
            continue;
        }
        let unit = match ch {
            'h' => 3600.0,
            'm' => 60.0,
            's' => 1.0,
            _ => return None,
        };
        let (v, t) = number(&std::mem::take(&mut digits))?;
        total += v * unit;
        tol = t * unit;
    }
    if !digits.is_empty() {
        let (v, t) = number(&digits)?;
        total += v;
        tol = t;
    }
    Some((total, tol))
}

fn statuses(s: &str) -> Option<Vec<u8>> {
    let s = s.replace([' ', '_', '-'], "");
    if s.is_empty() {
        return None;
    }
    match s.as_str() {
        "lh" => return Some(vec![LOVED_HERE]),
        "ca" => return Some(vec![CUSTOM_APPROVED]),
        _ => {}
    }
    let names: [(&str, &[u8]); 14] = [
        ("ranked", &[RANKED]),
        ("approved", &[APPROVED]),
        ("qualified", &[QUALIFIED]),
        ("loved", &[LOVED]),
        ("lovedhere", &[LOVED_HERE]),
        ("pending", &[PENDING]),
        ("wip", &[PENDING]),
        // osu!.db can't tell graveyard from pending.
        ("graveyard", &[GRAVEYARD, PENDING]),
        ("notsubmitted", &[NOT_SUBMITTED]),
        ("unknown", &[UNKNOWN]),
        ("custom", &[CUSTOM, CUSTOM_APPROVED]),
        ("customapproved", &[CUSTOM_APPROVED]),
        ("customunapproved", &[CUSTOM]),
        ("tja", &[TJA]),
    ];
    names
        .iter()
        .find(|(name, _)| name.starts_with(&s))
        .map(|(_, codes)| codes.to_vec())
}

fn is_epic_word(s: &str) -> bool {
    !s.is_empty() && "epic".starts_with(&s.to_lowercase())
}

fn id(s: &str) -> Option<(f64, f64)> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number(s)
}

fn cond(key: &str, op: Op, value: &str) -> Option<Cond> {
    let num = |key: Num, parsed: Option<(f64, f64)>| {
        parsed.map(|(value, tolerance)| Cond::Num {
            key,
            op,
            value,
            tolerance,
        })
    };
    let text = |field: Field| match op {
        Op::Eq | Op::Ne if !value.is_empty() => Some(Cond::Text {
            field,
            negated: op == Op::Ne,
            value: value.to_lowercase(),
        }),
        _ => None,
    };
    match key.to_lowercase().as_str() {
        "star" | "stars" | "sr" => num(Num::Stars, number(value)),
        "od" => num(Num::Od, number(value)),
        "hp" => num(Num::Hp, number(value)),
        "bpm" => num(Num::Bpm, number(value)),
        "length" | "len" => num(Num::Length, length(value)),
        "played" => num(Num::Played, number(value)),
        "id" | "bid" | "beatmapid" | "mapid" => num(Num::BeatmapId, id(value)),
        "set" | "setid" | "sid" | "beatmapset" | "beatmapsetid" => num(Num::SetId, id(value)),
        "status" if is_epic_word(value) => match op {
            Op::Eq | Op::Ne => Some(Cond::Epic {
                negated: op == Op::Ne,
            }),
            _ => None,
        },
        "status" => statuses(&value.to_lowercase()).map(|codes| Cond::Status { op, codes }),
        "creator" | "mapper" | "author" => text(Field::Creator),
        "artist" => text(Field::Artist),
        "title" => text(Field::Title),
        "diff" | "version" => text(Field::Version),
        "tag" | "tags" => text(Field::Tags),
        "source" => text(Field::Source),
        "collection" | "col" => match op {
            Op::Eq | Op::Ne if !value.is_empty() => Some(Cond::Collection {
                negated: op == Op::Ne,
                name: if value.eq_ignore_ascii_case("none") {
                    InCollection::None
                } else {
                    InCollection::Named(value.to_lowercase())
                },
            }),
            _ => None,
        },
        _ => None,
    }
}

fn compare(op: Op, have: f64, value: f64, tolerance: f64) -> bool {
    let equal = (have - value).abs() < tolerance;
    match op {
        Op::Eq => equal,
        Op::Ne => !equal,
        Op::Lt => have < value,
        Op::Le => have <= value,
        Op::Gt => have > value,
        Op::Ge => have >= value,
    }
}

#[derive(Clone, Debug)]
pub struct Text {
    label: String,
    creator: String,
    pub artist: String,
    pub title: String,
    unicode: Option<Box<[String; 2]>>,
    version: String,
    tags: String,
    source: String,
}

impl Text {
    pub fn new(meta: &crate::beatmap::Meta, label: &str) -> Self {
        Self {
            label: label.to_lowercase(),
            creator: meta.creator.to_lowercase(),
            artist: meta.artist.to_lowercase(),
            title: meta.title.to_lowercase(),
            unicode: meta
                .original
                .as_ref()
                .map(|o| Box::new([o.artist.to_lowercase(), o.title.to_lowercase()])),
            version: meta.version.to_lowercase(),
            tags: meta.tags.to_lowercase(),
            source: meta.source.to_lowercase(),
        }
    }
}

fn fmt_filter_num(v: f64) -> String {
    let rounded = (v * 1_000_000.0).round() / 1_000_000.0;
    let s = format!("{rounded:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

fn is_filter_key(key: &str) -> bool {
    matches!(
        key.to_lowercase().as_str(),
        "star"
            | "stars"
            | "sr"
            | "od"
            | "hp"
            | "bpm"
            | "length"
            | "len"
            | "played"
            | "id"
            | "bid"
            | "beatmapid"
            | "mapid"
            | "set"
            | "setid"
            | "sid"
            | "beatmapset"
            | "beatmapsetid"
            | "status"
            | "creator"
            | "mapper"
            | "author"
            | "artist"
            | "title"
            | "diff"
            | "version"
            | "tag"
            | "tags"
            | "source"
            | "collection"
            | "col"
    )
}

impl Query {
    /// Whether `raw` ends with an incomplete filter token like `star>`, `od=`, or `status=`
    /// (typing in progress, before a value has been entered).
    pub fn has_incomplete_filter(raw: &str) -> bool {
        let Some(last) = tokens(raw).pop() else {
            return false;
        };
        let Some((key, _, value)) = split(&last) else {
            return false;
        };
        value.is_empty() && is_filter_key(key)
    }

    /// Plain text terms to send to a remote search API: bare words plus positive text-field values
    /// (`artist=`, `title=`, `creator=`, `diff=`, `tag=`, `source=`).
    pub fn remote_text(&self) -> String {
        let mut parts: Vec<&str> = self.words.iter().map(String::as_str).collect();
        for c in &self.conds {
            if let Cond::Text {
                negated: false,
                value,
                ..
            } = c
            {
                parts.push(value.as_str());
            }
        }
        parts.join(" ")
    }

    /// Whether the query has any parsed filter condition beyond plain words.
    pub fn has_filters(&self) -> bool {
        !self.conds.is_empty()
    }

    /// Meilisearch filter expression (without outer brackets) for osu! mirrors that support
    /// `[...]` bracket filtering (`osu.direct`, `mirror.hinamizawa.ai`).
    pub fn meilisearch_filter(&self) -> Option<String> {
        let mut parts = Vec::new();
        for c in &self.conds {
            let Cond::Num {
                key,
                op,
                value,
                tolerance,
            } = c
            else {
                continue;
            };
            let field = match key {
                Num::Stars => "beatmaps.difficulty_rating",
                Num::Od => "beatmaps.accuracy",
                Num::Hp => "beatmaps.drain",
                Num::Bpm => "beatmaps.bpm",
                Num::Length => "beatmaps.total_length",
                Num::SetId => "id",
                Num::BeatmapId | Num::Played => continue,
            };
            match op {
                Op::Gt => parts.push(format!("{field}>{}", fmt_filter_num(*value))),
                Op::Ge => parts.push(format!("{field}>={}", fmt_filter_num(*value))),
                Op::Lt => parts.push(format!("{field}<{}", fmt_filter_num(*value))),
                Op::Le => parts.push(format!("{field}<={}", fmt_filter_num(*value))),
                Op::Eq if *key == Num::SetId => parts.push(format!("{field}={}", *value as u64)),
                Op::Eq => {
                    let lo = (value - tolerance).max(0.0);
                    let hi = value + tolerance;
                    parts.push(format!(
                        "{field}>={} AND {field}<={}",
                        fmt_filter_num(lo),
                        fmt_filter_num(hi)
                    ));
                }
                Op::Ne if *key == Num::SetId => parts.push(format!("{field}!={}", *value as u64)),
                Op::Ne => {}
            }
        }
        (!parts.is_empty()).then(|| parts.join(" AND "))
    }

    /// Positive `status=` target codes in the query, if any (e.g. `status=lh` -> `[LOVED_HERE]`).
    pub fn positive_status_codes(&self) -> Option<&[u8]> {
        self.conds.iter().find_map(|c| match c {
            Cond::Status { op: Op::Eq, codes } => Some(codes.as_slice()),
            _ => None,
        })
    }

    /// Whether the query positively asks for `status=epic`.
    pub fn asks_epic_positive(&self) -> bool {
        self.conds
            .iter()
            .any(|c| matches!(c, Cond::Epic { negated: false }))
    }

    /// Whether the query asks about the EPIC mark (`Facts::epic`): working it out for every map
    /// costs a search, so a client leaves it false when nothing asks.
    pub fn asks_epic(&self) -> bool {
        self.conds.iter().any(|c| matches!(c, Cond::Epic { .. }))
    }

    /// Whether the query filters on maps' ranked statuses (`status=`): what osu!.db or the
    /// mirrors say of them changes what it lists.
    pub fn asks_status(&self) -> bool {
        self.conds.iter().any(|c| matches!(c, Cond::Status { .. }))
    }

    pub fn asks_od_or_hp(&self) -> bool {
        self.conds.iter().any(|c| {
            matches!(
                c,
                Cond::Num {
                    key: Num::Od | Num::Hp,
                    ..
                }
            )
        })
    }

    /// Whether the query filters on when maps were last played (`played`, `unplayed`).
    pub fn asks_played(&self) -> bool {
        self.conds.iter().any(|c| {
            matches!(
                c,
                Cond::Unplayed
                    | Cond::Num {
                        key: Num::Played,
                        ..
                    }
            )
        })
    }

    pub fn parse(s: &str) -> Query {
        let mut q = Query::default();
        for t in tokens(s) {
            if t.eq_ignore_ascii_case("unplayed") {
                q.conds.push(Cond::Unplayed);
                continue;
            }
            match split(&t).and_then(|(key, op, value)| cond(key, op, value)) {
                Some(c) => q.conds.push(c),
                None => q.words.push(t.to_lowercase()),
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.conds.is_empty()
    }

    /// Whether `matches_text` reads its `Facts`: without such filters (words, text fields,
    /// collections) any facts do.
    pub fn needs_facts(&self) -> bool {
        self.conds.iter().any(|c| {
            matches!(
                c,
                Cond::Num { .. } | Cond::Status { .. } | Cond::Epic { .. } | Cond::Unplayed
            )
        })
    }

    /// The `collection=` filters (`!=` when negated), for the caller to apply: `matches_text`
    /// lets everything through them.
    pub fn collections(&self) -> impl Iterator<Item = (&InCollection, bool)> {
        self.conds.iter().filter_map(|c| match c {
            Cond::Collection { negated, name } => Some((name, *negated)),
            _ => None,
        })
    }

    /// Filters on what the background analysis works out (stars, length, BPM).
    pub fn needs_info(&self) -> bool {
        self.conds.iter().any(|c| {
            matches!(
                c,
                Cond::Num {
                    key: Num::Stars | Num::Length | Num::Bpm,
                    ..
                }
            )
        })
    }

    #[cfg(test)]
    pub fn matches(&self, meta: &crate::beatmap::Meta, label: &str, facts: &Facts) -> bool {
        self.matches_text(meta, &Text::new(meta, label), facts)
    }

    pub fn matches_text(&self, meta: &crate::beatmap::Meta, text: &Text, facts: &Facts) -> bool {
        let words = self.words.iter().all(|w| {
            let w = w.as_str();
            text.label.contains(w)
                || text
                    .unicode
                    .as_ref()
                    .is_some_and(|u| u.iter().any(|n| n.contains(w)))
                || text.creator.contains(w)
                || text.tags.contains(w)
                || text.source.contains(w)
                || w.parse::<u32>()
                    .is_ok_and(|n| meta.beatmap_id == Some(n) || meta.set_id == Some(n))
        });
        words
            && self.conds.iter().all(|c| match c {
                Cond::Num {
                    key,
                    op,
                    value,
                    tolerance,
                } => {
                    let have = match key {
                        Num::Stars => facts.stars,
                        Num::Od => Some(meta.od),
                        Num::Hp => Some(meta.hp),
                        Num::Bpm => facts.bpm,
                        Num::Length => facts.length_s,
                        Num::Played => facts.played_days,
                        Num::BeatmapId => meta.beatmap_id.map(f64::from),
                        Num::SetId => meta.set_id.map(f64::from),
                    };
                    have.is_some_and(|h| compare(*op, h, *value, *tolerance))
                }
                Cond::Text {
                    field,
                    negated,
                    value,
                } => {
                    let (have, also) = match field {
                        Field::Creator => (&text.creator, None),
                        Field::Artist => (&text.artist, text.unicode.as_ref().map(|u| &u[0])),
                        Field::Title => (&text.title, text.unicode.as_ref().map(|u| &u[1])),
                        Field::Version => (&text.version, None),
                        Field::Tags => (&text.tags, None),
                        Field::Source => (&text.source, None),
                    };
                    let v = value.as_str();
                    (have.contains(v) || also.is_some_and(|a| !a.is_empty() && a.contains(v)))
                        != *negated
                }
                Cond::Status { op, codes } => match op {
                    Op::Eq => codes.contains(&facts.status),
                    Op::Ne => !codes.contains(&facts.status),
                    // Ordered as osu! has them (graveyard with pending).
                    _ => {
                        let rank = |c: u8| {
                            if c == GRAVEYARD {
                                PENDING as f64
                            } else if c == LOVED_HERE {
                                LOVED as f64
                            } else if c >= CUSTOM {
                                NOT_SUBMITTED as f64
                            } else {
                                c as f64
                            }
                        };
                        compare(*op, rank(facts.status), rank(codes[0]), 0.5)
                    }
                },
                Cond::Epic { negated } => facts.epic != *negated,
                Cond::Unplayed => facts.played_days.is_none(),
                Cond::Collection { .. } => true,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Meta;

    #[test]
    fn only_filters_on_numbers_status_epic_or_plays_need_the_maps_facts() {
        for (typed, needs) in [
            ("", false),
            ("artist title", false),
            ("artist=camellia creator=nyanko", false),
            ("collection=\"warm up\"", false),
            ("stars>5", true),
            ("length<90 bpm>200", true),
            ("status=ranked", true),
            ("status=epic", true),
            ("unplayed", true),
            ("artist stars<3", true),
        ] {
            assert_eq!(Query::parse(typed).needs_facts(), needs, "{typed:?}");
        }
        let meta = Meta {
            artist: "Camellia".into(),
            title: "Ghost".into(),
            ..Default::default()
        };
        let q = Query::parse("camellia");
        assert!(q.matches(&meta, "Camellia - Ghost", &Facts::default()));
    }

    fn meta() -> Meta {
        Meta {
            artist: "Camellia".into(),
            title: "Ghost".into(),
            creator: "Mapper".into(),
            version: "Inner Oni".into(),
            od: 6.5,
            hp: 5.0,
            ..Default::default()
        }
    }

    fn facts() -> Facts {
        Facts {
            stars: Some(5.23),
            length_s: Some(150.0),
            bpm: Some(180.0),
            played_days: Some(3.0),
            status: RANKED,
            epic: false,
        }
    }

    fn hit(q: &str) -> bool {
        Query::parse(q).matches(&meta(), "Camellia - Ghost [Inner Oni]", &facts())
    }

    #[test]
    fn numbers_compare_to_the_precision_typed() {
        for q in [
            "sr>5",
            "stars>=5.23",
            "sr=5",
            "sr=5.2",
            "star:5.23",
            "sr<6",
            "sr!=4",
            "od=6.5",
            "hp<=5",
            "bpm=180",
            "bpm>179.5",
        ] {
            assert!(hit(q), "{q}");
        }
        for q in ["sr>6", "sr=5.3", "sr<5", "sr!=5", "od>7", "hp>5", "bpm<180"] {
            assert!(!hit(q), "{q}");
        }
    }

    #[test]
    fn collection_filters_are_parsed_for_the_caller_and_pass_here() {
        let q = Query::parse(r#"ghost collection="Warm Up" col!=dans collection=NONE"#);
        assert_eq!(
            q.collections().collect::<Vec<_>>(),
            vec![
                (&InCollection::Named("warm up".into()), false),
                (&InCollection::Named("dans".into()), true),
                (&InCollection::None, false),
            ]
        );
        assert!(q.matches(&meta(), "Camellia - Ghost [Inner Oni]", &facts()));
        let q = Query::parse("collection=");
        assert_eq!(q.collections().count(), 0);
        assert!(!q.is_empty());
    }

    #[test]
    fn lengths_take_units_and_minutes() {
        for q in [
            "length=150",
            "length=2:30",
            "len=2m30s",
            "length>2m",
            "length<3m",
            "length=150000ms",
            "length<=150s",
        ] {
            assert!(hit(q), "{q}");
        }
        for q in ["length>2:30", "length<1m", "length=3m"] {
            assert!(!hit(q), "{q}");
        }
    }

    #[test]
    fn statuses_by_letter_word_or_order() {
        for q in [
            "status=r",
            "status=ranked",
            "status:rank",
            "status!=l",
            "status>=r",
            "status<l",
            "status>p",
        ] {
            assert!(hit(q), "{q}");
        }
        for q in ["status=l", "status=g", "status>r"] {
            assert!(!hit(q), "{q}");
        }
        let pending = Facts {
            status: PENDING,
            ..facts()
        };
        assert!(Query::parse("status=g").matches(&meta(), "", &pending));
        assert!(Query::parse("status=p").matches(&meta(), "", &pending));
        let graveyard = Facts {
            status: GRAVEYARD,
            ..facts()
        };
        assert!(!Query::parse("status=p").matches(&meta(), "", &graveyard));
        assert!(Query::parse("status<r").matches(&meta(), "", &graveyard));
    }

    #[test]
    fn epic_goes_by_the_mark_on_top_of_the_status() {
        let epic = Facts {
            epic: true,
            ..facts()
        };
        for q in ["status=epic", "status=e", "STATUS:Ep", "status=r"] {
            assert!(Query::parse(q).matches(&meta(), "", &epic), "{q}");
        }
        assert!(!Query::parse("status!=epic").matches(&meta(), "", &epic));
        assert!(Query::parse("artist status!=e").asks_epic());
        assert!(!Query::parse("epic status=r").asks_epic());
        assert!(!hit("status=epic"));
        assert!(hit("status!=epic"));
        assert!(!hit("status>epic"));
        let label = "Camellia - Epic Ghost [Inner Oni]";
        assert!(Query::parse("epic").matches(&meta(), label, &facts()));
    }

    #[test]
    fn text_fields_words_and_quotes() {
        for q in [
            "ghost",
            "GHOST cam",
            "mapper",
            "creator=map",
            "artist=camellia title=ghost",
            "diff=oni",
            "artist!=xi",
            "title=\"gho\"",
            "sr>5 ghost status=r",
        ] {
            assert!(hit(q), "{q}");
        }
        for q in [
            "ghost xi",
            "artist=xi",
            "creator!=mapper",
            "diff=\"muzukashii\"",
        ] {
            assert!(!hit(q), "{q}");
        }
        assert_eq!(Query::parse("ar=9").words, ["ar=9"]);
        assert_eq!(Query::parse("sr>abc").words, ["sr>abc"]);
        assert!(Query::parse("").is_empty());
    }

    fn tagged() -> Meta {
        Meta {
            tags: "Vocaloid Touhou  Speedcore".into(),
            source: "Touhou Project".into(),
            set_id: Some(456),
            beatmap_id: Some(123),
            ..meta()
        }
    }

    fn hit_tagged(q: &str) -> bool {
        Query::parse(q).matches(&tagged(), "Camellia - Ghost [Inner Oni]", &facts())
    }

    #[test]
    fn words_find_tags_and_source() {
        for q in [
            "vocaloid",
            "SPEEDCORE ghost",
            "touhou",
            "project",
            "tag=vocal",
            "tags:touhou",
            "source=\"touhou proj\"",
            "source!=anime",
        ] {
            assert!(hit_tagged(q), "{q}");
        }
        for q in ["anime", "tag=anime", "source=vocaloid", "tag!=touhou"] {
            assert!(!hit_tagged(q), "{q}");
        }
        assert!(!hit("vocaloid") && !hit("source=touhou"));
    }

    #[test]
    fn numbers_find_beatmap_and_set_ids() {
        for q in [
            "123",
            "456",
            "id=123",
            "set=456",
            "setid:456",
            "bid=123",
            "id<200",
            "set>=456",
            "ghost 123",
        ] {
            assert!(hit_tagged(q), "{q}");
        }
        for q in ["12", "1234", "id=456", "set=123", "id>123", "id=abc"] {
            assert!(!hit_tagged(q), "{q}");
        }
        assert!(!hit("123") && !hit("id=1"));
        let titled = Meta {
            title: "Route 66".into(),
            ..meta()
        };
        assert!(Query::parse("66").matches(&titled, "Camellia - Route 66 [Oni]", &facts()));
    }

    #[test]
    fn a_cache_from_before_tags_still_loads() {
        let old = r#"{"title":"T","artist":"A","creator":"C","version":"V","audio_file":"a.mp3","preview_time":0.0,"audio_lead_in":0.0,"mode":1,"od":5.0,"hp":5.0,"background":null,"slider_multiplier":1.4,"slider_tick_rate":1.0,"format_version":14,"set_id":7,"beatmap_id":8}"#;
        let m: Meta = serde_json::from_str(old).unwrap();
        assert!(m.tags.is_empty() && m.source.is_empty());
        assert!(Query::parse("7").matches(&m, "A - T [V]", &facts()));
    }

    #[test]
    fn names_in_their_own_script_are_found_too() {
        let m = Meta {
            title: "Tolko zvyozdy nad nami".into(),
            artist: "hxvvxn".into(),
            original: Some(Box::new(crate::beatmap::OriginalNames {
                title: "только звёзды над нами".into(),
                artist: "хввхн".into(),
            })),
            ..meta()
        };
        let label = "hxvvxn - Tolko zvyozdy nad nami [Oni]";
        for q in [
            "звёзды",
            "tolko",
            "title=звёзды",
            "title=tolko",
            "artist=хввхн",
        ] {
            assert!(Query::parse(q).matches(&m, label, &facts()), "{q}");
        }
        assert!(!Query::parse("title!=звёзды").matches(&m, label, &facts()));
        assert!(!Query::parse("artist=звёзды").matches(&m, label, &facts()));
    }

    #[test]
    fn played_and_unplayed() {
        assert!(hit("played<7") && !hit("played>7") && !hit("unplayed"));
        let never = Facts {
            played_days: None,
            ..facts()
        };
        assert!(Query::parse("unplayed").matches(&meta(), "", &never));
        assert!(!Query::parse("played>7").matches(&meta(), "", &never));
    }

    #[test]
    fn status_and_played_filters_are_told_apart_in_any_case() {
        for q in ["status=ranked", "STATUS=Loved", "ar status!=graveyard"] {
            assert!(Query::parse(q).asks_status(), "{q}");
            assert!(!Query::parse(q).asks_played(), "{q}");
        }
        for q in ["unplayed", "UNPLAYED", "Unplayed", "played<7", "PLAYED>30"] {
            assert!(Query::parse(q).asks_played(), "{q}");
            assert!(!Query::parse(q).asks_status(), "{q}");
        }
        for q in ["statusquo", "replayed", "status=epic", "sr>5"] {
            let p = Query::parse(q);
            assert!(!p.asks_status() && !p.asks_played(), "{q}");
        }
    }

    #[test]
    fn unknown_numbers_dont_match_until_known() {
        let analysing = Facts {
            stars: None,
            ..facts()
        };
        assert!(!Query::parse("sr>1").matches(&meta(), "", &analysing));
        assert!(Query::parse("sr>1").needs_info() && !Query::parse("od>1 status=r").needs_info());
    }

    #[test]
    fn loved_and_loved_here_statuses_are_searched_separately() {
        let osu_loved = Facts {
            status: LOVED,
            ..facts()
        };
        let loved_here = Facts {
            status: LOVED_HERE,
            ..facts()
        };
        for q in ["status=l", "status=lov", "status=loved", "status!=lh"] {
            assert!(Query::parse(q).matches(&meta(), "", &osu_loved), "{q}");
            assert!(!Query::parse(q).matches(&meta(), "", &loved_here), "{q}");
        }
        for q in [
            "status=lh",
            "status=loved_here",
            "status=loved-here",
            "status=lovedhere",
            "status=loved_h",
            "status!=loved",
        ] {
            assert!(Query::parse(q).matches(&meta(), "", &loved_here), "{q}");
            assert!(!Query::parse(q).matches(&meta(), "", &osu_loved), "{q}");
        }
        assert!(Query::parse("status>=r").matches(&meta(), "", &osu_loved));
        assert!(Query::parse("status>=r").matches(&meta(), "", &loved_here));
    }

    #[test]
    fn custom_status_annotations_separate_approved_and_unapproved() {
        let custom = Facts {
            status: CUSTOM,
            ..facts()
        };
        let approved = Facts {
            status: CUSTOM_APPROVED,
            ..facts()
        };
        for q in ["status=c", "status=custom"] {
            assert!(Query::parse(q).matches(&meta(), "", &custom), "{q}");
            assert!(Query::parse(q).matches(&meta(), "", &approved), "{q}");
        }
        for q in ["status=ca", "status=custom_approved", "status=custom_a"] {
            assert!(!Query::parse(q).matches(&meta(), "", &custom), "{q}");
            assert!(Query::parse(q).matches(&meta(), "", &approved), "{q}");
        }
        for q in ["status=custom_unapproved", "status=custom_u"] {
            assert!(Query::parse(q).matches(&meta(), "", &custom), "{q}");
            assert!(!Query::parse(q).matches(&meta(), "", &approved), "{q}");
        }
    }

    #[test]
    fn meilisearch_filter_and_remote_text_translate_query_for_mirrors() {
        let q = Query::parse("Camellia stars>5 bpm>=180 od=8 length<2:30");
        assert_eq!(q.remote_text(), "camellia");
        assert_eq!(
            q.meilisearch_filter().as_deref(),
            Some(
                "beatmaps.difficulty_rating>5 AND beatmaps.bpm>=180 AND beatmaps.accuracy>=7.5 AND beatmaps.accuracy<=8.5 AND beatmaps.total_length<150"
            )
        );
        let q2 = Query::parse("creator=skidooskei stars=5.2 set=1164599 hp>=6");
        assert_eq!(q2.remote_text(), "skidooskei");
        assert_eq!(
            q2.meilisearch_filter().as_deref(),
            Some(
                "beatmaps.difficulty_rating>=5.15 AND beatmaps.difficulty_rating<=5.25 AND id=1164599 AND beatmaps.drain>=6"
            )
        );
        assert!(Query::has_incomplete_filter("star>"));
        assert!(Query::has_incomplete_filter("camellia od="));
        assert!(Query::has_incomplete_filter("status="));
        assert!(Query::has_incomplete_filter("bpm<="));
        assert!(!Query::has_incomplete_filter("star>5"));
        assert!(!Query::has_incomplete_filter("camellia"));
        assert!(!Query::has_incomplete_filter("unknown="));
    }
}
