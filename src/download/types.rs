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
    CustomApproved,
    Custom,
    LovedHere,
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

    pub const OURS: [Category; 4] = [
        Category::CustomApproved,
        Category::LovedHere,
        Category::Epic,
        Category::Custom,
    ];

    pub fn is_ours(self) -> bool {
        Category::OURS.contains(&self)
    }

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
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

    pub const OURS: [SortKey; 5] = [
        SortKey::Relevance,
        SortKey::Title,
        SortKey::Artist,
        SortKey::Ranked,
        SortKey::Plays,
    ];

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

    pub fn default_desc(self) -> bool {
        !matches!(self, SortKey::Title | SortKey::Artist | SortKey::Difficulty)
    }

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
    pub genre_id: Option<u8>,
    pub language_id: Option<u8>,
    pub tags: String,
    pub source: String,
    /// `None` for an osu! set.
    pub custom: Option<CustomSet>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomSet {
    pub approved: bool,
    pub version: u32,
    pub bytes: u64,
    /// Seconds since Unix epoch of its last upload.
    pub updated: u64,
    pub tko: bool,
    pub background: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    /// osu! beatmap ID (0 when unknown).
    pub id: u32,
    pub version: String,
    pub stars: f32,
    pub bpm: f32,
    pub od: f32,
    pub hp: f32,
    pub length_s: u32,
}

impl SetInfo {
    pub fn same(&self, other: &SetInfo) -> bool {
        self.id == other.id && self.custom.is_some() == other.custom.is_some()
    }

    pub fn is_osu_set(&self, id: Option<u32>) -> bool {
        self.custom.is_none() && Some(self.id) == id
    }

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
