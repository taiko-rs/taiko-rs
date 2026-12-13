/// Search categories, like the osu! website's (beatmap status filters).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    HasLeaderboard,
    Ranked,
    Qualified,
    Loved,
    Pending,
    Wip,
    Graveyard,
    Any,
    /// Custom sets on the taiko.rs website that give pp.
    CustomApproved,
    /// Every custom set on the taiko.rs website.
    Custom,
    /// osu! sets loved on the taiko.rs server (they give pp there), from the mirrors.
    LovedHere,
    /// Maps marked EPIC on the taiko.rs server: osu! sets from the mirrors, and custom sets.
    Epic,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::HasLeaderboard,
        Category::Ranked,
        Category::Qualified,
        Category::Loved,
        Category::Pending,
        Category::Wip,
        Category::Graveyard,
        Category::Any,
    ];

    /// The categories of taiko.rs's own maps: the website's custom sets, and the osu! sets
    /// loved on the server.
    pub const OURS: [Category; 4] = [
        Category::CustomApproved,
        Category::LovedHere,
        Category::Epic,
        Category::Custom,
    ];

    /// Whether this is one of taiko.rs's lists, not an osu! status.
    pub fn is_ours(self) -> bool {
        Category::OURS.contains(&self)
    }

    /// Whether this lists the taiko.rs website's custom sets (not osu! sets).
    pub fn is_custom(self) -> bool {
        matches!(self, Category::CustomApproved | Category::Custom)
    }

    pub fn name(self) -> &'static str {
        match self {
            Category::HasLeaderboard => "Has leaderboard",
            Category::Ranked => "Ranked",
            Category::Qualified => "Qualified",
            Category::Loved => "Loved",
            Category::Pending => "Pending",
            Category::Wip => "WIP",
            Category::Graveyard => "Graveyard",
            Category::Any => "Any",
            Category::CustomApproved => "Custom approved",
            Category::Custom => "All custom",
            Category::LovedHere => "Loved here",
            Category::Epic => "EPIC",
        }
    }

    /// osu! ranked status codes to ask for (empty: any).
    pub(super) fn statuses(self) -> &'static [i32] {
        match self {
            Category::HasLeaderboard => &[1, 2, 3, 4],
            Category::Ranked => &[1, 2],
            Category::Qualified => &[3],
            Category::Loved => &[4],
            Category::Pending => &[0],
            Category::Wip => &[-1],
            Category::Graveyard => &[-2],
            Category::Any
            | Category::CustomApproved
            | Category::Custom
            | Category::LovedHere
            | Category::Epic => &[],
        }
    }
}

/// Search orders, like the osu! website's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    /// The mirror's order (best match); with no search text, newest ranked first.
    Relevance,
    Title,
    Artist,
    Difficulty,
    Ranked,
    Rating,
    Plays,
    Favourites,
}

impl SortKey {
    pub const ALL: [SortKey; 8] = [
        SortKey::Relevance,
        SortKey::Title,
        SortKey::Artist,
        SortKey::Difficulty,
        SortKey::Ranked,
        SortKey::Rating,
        SortKey::Plays,
        SortKey::Favourites,
    ];

    /// The orders the taiko.rs website's maps can be listed in.
    pub const OURS: [SortKey; 5] = [
        SortKey::Relevance,
        SortKey::Title,
        SortKey::Artist,
        SortKey::Ranked,
        SortKey::Plays,
    ];

    /// What it's called for the taiko.rs website's maps (sent, not ranked; downloaded, not played).
    pub fn name_for_ours(self) -> &'static str {
        match self {
            SortKey::Ranked => "Updated",
            SortKey::Plays => "Downloads",
            key => key.name(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SortKey::Relevance => "Relevance",
            SortKey::Title => "Title",
            SortKey::Artist => "Artist",
            SortKey::Difficulty => "Difficulty",
            SortKey::Ranked => "Ranked",
            SortKey::Rating => "Rating",
            SortKey::Plays => "Plays",
            SortKey::Favourites => "Favourites",
        }
    }

    /// The natural direction when first picked (text A-Z, numbers high to low).
    pub fn default_desc(self) -> bool {
        !matches!(self, SortKey::Title | SortKey::Artist | SortKey::Difficulty)
    }

    /// osu.direct / mirror.hinamizawa.ai's name for it, when the mirror can sort on its side.
    pub(super) fn server(self) -> Option<&'static str> {
        match self {
            SortKey::Title => Some("title"),
            SortKey::Artist => Some("artist"),
            SortKey::Ranked => Some("ranked_date"),
            SortKey::Plays => Some("play_count"),
            SortKey::Favourites => Some("favourite_count"),
            SortKey::Relevance | SortKey::Difficulty | SortKey::Rating => None,
        }
    }

    /// mirror.nekoha.moe's `sort` parameter name, when it supports sorting that way itself.
    pub(super) fn nekoha(self) -> Option<&'static str> {
        match self {
            SortKey::Title => Some("title"),
            SortKey::Artist => Some("artist"),
            SortKey::Difficulty => Some("difficulty"),
            SortKey::Ranked => Some("ranked"),
            SortKey::Favourites => Some("favourites"),
            SortKey::Relevance | SortKey::Rating | SortKey::Plays => None,
        }
    }
}

/// osu! beatmapset genre IDs used by the mirrors (`genre_id` / `genre` query param).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OsuGenre {
    #[default]
    Any,
    VideoGame,
    Anime,
    Rock,
    Pop,
    Other,
    Novelty,
    HipHop,
    Electronic,
    Metal,
    Classical,
    Folk,
    Jazz,
}

impl OsuGenre {
    pub const ALL: [OsuGenre; 13] = [
        OsuGenre::Any,
        OsuGenre::Electronic,
        OsuGenre::Anime,
        OsuGenre::VideoGame,
        OsuGenre::Rock,
        OsuGenre::Pop,
        OsuGenre::Metal,
        OsuGenre::HipHop,
        OsuGenre::Classical,
        OsuGenre::Jazz,
        OsuGenre::Folk,
        OsuGenre::Novelty,
        OsuGenre::Other,
    ];

    pub fn id(self) -> Option<u8> {
        match self {
            OsuGenre::Any => None,
            OsuGenre::VideoGame => Some(2),
            OsuGenre::Anime => Some(3),
            OsuGenre::Rock => Some(4),
            OsuGenre::Pop => Some(5),
            OsuGenre::Other => Some(6),
            OsuGenre::Novelty => Some(7),
            OsuGenre::HipHop => Some(9),
            OsuGenre::Electronic => Some(10),
            OsuGenre::Metal => Some(11),
            OsuGenre::Classical => Some(12),
            OsuGenre::Folk => Some(13),
            OsuGenre::Jazz => Some(14),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OsuGenre::Any => "Any",
            OsuGenre::VideoGame => "Video Game",
            OsuGenre::Anime => "Anime",
            OsuGenre::Rock => "Rock",
            OsuGenre::Pop => "Pop",
            OsuGenre::Other => "Other",
            OsuGenre::Novelty => "Novelty",
            OsuGenre::HipHop => "Hip Hop",
            OsuGenre::Electronic => "Electronic",
            OsuGenre::Metal => "Metal",
            OsuGenre::Classical => "Classical",
            OsuGenre::Folk => "Folk",
            OsuGenre::Jazz => "Jazz",
        }
    }
}

/// osu! beatmapset language IDs used by the mirrors (`language_id` / `language` query param).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OsuLanguage {
    #[default]
    Any,
    English,
    Japanese,
    Chinese,
    Instrumental,
    Korean,
    French,
    German,
    Swedish,
    Spanish,
    Italian,
    Russian,
    Polish,
    Other,
}

impl OsuLanguage {
    pub const ALL: [OsuLanguage; 14] = [
        OsuLanguage::Any,
        OsuLanguage::Instrumental,
        OsuLanguage::Japanese,
        OsuLanguage::English,
        OsuLanguage::Korean,
        OsuLanguage::Chinese,
        OsuLanguage::Russian,
        OsuLanguage::French,
        OsuLanguage::German,
        OsuLanguage::Spanish,
        OsuLanguage::Italian,
        OsuLanguage::Polish,
        OsuLanguage::Swedish,
        OsuLanguage::Other,
    ];

    pub fn id(self) -> Option<u8> {
        match self {
            OsuLanguage::Any => None,
            OsuLanguage::English => Some(2),
            OsuLanguage::Japanese => Some(3),
            OsuLanguage::Chinese => Some(4),
            OsuLanguage::Instrumental => Some(5),
            OsuLanguage::Korean => Some(6),
            OsuLanguage::French => Some(7),
            OsuLanguage::German => Some(8),
            OsuLanguage::Swedish => Some(9),
            OsuLanguage::Spanish => Some(10),
            OsuLanguage::Italian => Some(11),
            OsuLanguage::Russian => Some(12),
            OsuLanguage::Polish => Some(13),
            OsuLanguage::Other => Some(14),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OsuLanguage::Any => "Any",
            OsuLanguage::English => "English",
            OsuLanguage::Japanese => "Japanese",
            OsuLanguage::Chinese => "Chinese",
            OsuLanguage::Instrumental => "Instrumental",
            OsuLanguage::Korean => "Korean",
            OsuLanguage::French => "French",
            OsuLanguage::German => "German",
            OsuLanguage::Swedish => "Swedish",
            OsuLanguage::Spanish => "Spanish",
            OsuLanguage::Italian => "Italian",
            OsuLanguage::Russian => "Russian",
            OsuLanguage::Polish => "Polish",
            OsuLanguage::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SearchFilter {
    pub genre: OsuGenre,
    pub language: OsuLanguage,
}

impl SearchFilter {
    pub fn is_any(self) -> bool {
        self.genre == OsuGenre::Any && self.language == OsuLanguage::Any
    }

    pub fn matches(self, set: &SetInfo) -> bool {
        self.genre.id().is_none_or(|g| set.genre_id == Some(g))
            && self
                .language
                .id()
                .is_none_or(|l| set.language_id == Some(l))
    }
}

/// A beatmap set found on a mirror (only its taiko difficulties are kept), or a custom set on
/// the taiko.rs website (`custom` is then set and `id` is the website's number, not osu!'s).
#[derive(Clone, Debug, Default)]
pub struct SetInfo {
    pub id: u32,
    pub artist: String,
    pub title: String,
    pub creator: String,
    pub status: String,
    /// Taiko difficulties, easiest first.
    pub diffs: Vec<Diff>,
    pub play_count: u64,
    pub favourite_count: u64,
    pub rating: f32,
    /// ISO 8601, empty if never ranked.
    pub ranked_date: String,
    /// osu! genre_id when reported by the mirror.
    pub genre_id: Option<u8>,
    /// osu! language_id when reported by the mirror.
    pub language_id: Option<u8>,
    /// What the website says of a custom set (None: an osu! set).
    pub custom: Option<CustomSet>,
}

/// A custom set on the taiko.rs website.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomSet {
    /// Every difficulty of it is approved (it gives pp).
    pub approved: bool,
    /// Its upload count: a new version replaces the old on the website.
    pub version: u32,
    /// The archive's size.
    pub bytes: u64,
    /// Seconds since 1970 of its last upload.
    pub updated: u64,
    /// A difficulty of it is a `.tko` (plays only in taiko.rs).
    pub tko: bool,
    /// The website has its background (`/c/<id>/bg`), for the download tab's cover.
    pub background: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    /// osu! beatmap ID (0 when unknown).
    pub id: u32,
    pub version: String,
    pub stars: f32,
}

impl SetInfo {
    /// Whether `other` is the same set: the website's custom numbers aren't osu!'s.
    pub fn same(&self, other: &SetInfo) -> bool {
        self.id == other.id && self.custom.is_some() == other.custom.is_some()
    }

    /// Whether this is osu! set `id` (never a custom set).
    pub fn is_osu_set(&self, id: Option<u32>) -> bool {
        self.custom.is_none() && Some(self.id) == id
    }

    /// Folder name like osu! uses: "123456 Artist - Title", made safe for any filesystem. A
    /// custom set's is "c12 Artist - Title", which no osu! set number is read from.
    pub fn folder_name(&self) -> String {
        let prefix = if self.custom.is_some() { "c" } else { "" };
        let raw = format!("{prefix}{} {} - {}", self.id, self.artist, self.title);
        let clean: String = raw
            .chars()
            .map(|c| {
                if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        clean
            .trim_end_matches(['.', ' '])
            .chars()
            .take(120)
            .collect()
    }
}
