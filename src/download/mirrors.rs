use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SearchStyle {
    /// osu! API v2-style mirrors returning a JSON array, offset-paginated (`mode=1`, integer `status`).
    V2 {
        query_key: &'static str,
        amount_key: &'static str,
        server_sort: bool,
        server_genre_lang: bool,
    },
    /// mirror.nekoha.moe: returns `{"beatmapsets": [...]}`, 1-based `page` of 100 (`mode=taiko`, named `status`).
    Nekoha,
}

#[derive(Clone, Copy)]
pub(crate) struct Mirror {
    pub(crate) name: &'static str,
    pub(crate) search: &'static str,
    pub(crate) search_style: SearchStyle,
    /// A set's details (osu! API v2 beatmapset) by its ID.
    pub(crate) set: &'static str,
    pub(crate) download: &'static str,
    /// Raw `.osu` file by beatmap ID (preview fallback).
    pub(crate) osu: &'static str,
}

/// Default order before the adaptive router learns which mirror works best for this connection.
/// `mirror.nekoha.moe` has no Cloudflare and no rate limits, `mirror.hinamizawa.ai` speaks the
/// same v2 API as `osu.direct`, and `catboy.best` rate-limits downloads (425) and blocks some
/// regions (403).
pub(super) const MIRRORS: [Mirror; 4] = [
    Mirror {
        name: "osu.direct",
        search: "https://osu.direct/api/v2/search",
        search_style: SearchStyle::V2 {
            query_key: "query",
            amount_key: "amount",
            server_sort: true,
            server_genre_lang: false,
        },
        set: "https://osu.direct/api/v2/s/",
        download: "https://osu.direct/api/d/",
        osu: "https://osu.direct/api/osu/",
    },
    Mirror {
        name: "mirror.nekoha.moe",
        search: "https://mirror.nekoha.moe/api/search",
        search_style: SearchStyle::Nekoha,
        set: "https://mirror.nekoha.moe/api/beatmapset/",
        download: "https://mirror.nekoha.moe/api/download/",
        osu: "https://mirror.nekoha.moe/api/osu/",
    },
    Mirror {
        name: "mirror.hinamizawa.ai",
        search: "https://mirror.hinamizawa.ai/api/v2/search",
        search_style: SearchStyle::V2 {
            query_key: "q",
            amount_key: "amount",
            server_sort: true,
            server_genre_lang: true,
        },
        set: "https://mirror.hinamizawa.ai/api/v2/s/",
        download: "https://mirror.hinamizawa.ai/api/d/",
        osu: "https://mirror.hinamizawa.ai/api/osu/",
    },
    Mirror {
        name: "catboy.best",
        search: "https://catboy.best/api/v2/search",
        search_style: SearchStyle::V2 {
            query_key: "q",
            amount_key: "limit",
            server_sort: false,
            server_genre_lang: false,
        },
        set: "https://catboy.best/api/v2/s/",
        download: "https://catboy.best/d/",
        osu: "https://catboy.best/osu/",
    },
];

/// Download-only `.osz` mirrors (no public search/metadata API without an API key).
const EXTRA_DOWNLOAD_MIRRORS: [(&str, &str); 1] = [("beatconnect.io", "https://beatconnect.io/b/")];

pub(super) fn default_mirror_order() -> Vec<String> {
    MIRRORS
        .iter()
        .map(|m| m.name.to_string())
        .chain(EXTRA_DOWNLOAD_MIRRORS.iter().map(|(n, _)| (*n).to_string()))
        .collect()
}

pub(super) fn is_known_mirror(name: &str) -> bool {
    MIRRORS.iter().any(|m| m.name == name) || EXTRA_DOWNLOAD_MIRRORS.iter().any(|(n, _)| *n == name)
}

pub(super) fn is_reserve_mirror(name: &str) -> bool {
    EXTRA_DOWNLOAD_MIRRORS.iter().any(|(n, _)| *n == name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FailureKind {
    /// 403 Forbidden (geo-block / guard ban): long cooldown and demote to the back.
    Blocked,
    /// 429 Too Many Requests: longer cooldown without permanent demotion.
    RateLimited,
    /// 5xx, 425, timeout, slow transfer, network or parse error: escalating cooldown.
    Transient,
}

#[derive(Default, Clone)]
struct MirrorHealth {
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
    blocked: bool,
}

impl MirrorHealth {
    pub(super) fn in_cooldown(&self, now: Instant) -> bool {
        self.cooldown_until.is_some_and(|until| now < until)
    }

    fn unhealthy(&self, now: Instant) -> bool {
        self.blocked || self.in_cooldown(now)
    }
}

/// Cooldown after a 403 Forbidden (geo-block / guard ban).
const BLOCKED_COOLDOWN: Duration = Duration::from_secs(30 * 60);

/// Cooldown after a 429 Too Many Requests response (e.g. beatconnect.io's hourly cap).
const RATE_LIMITED_COOLDOWN: Duration = Duration::from_secs(15 * 60);

/// Escalating cooldowns for consecutive transient failures (503, 425, timeouts, resets).
fn transient_cooldown(consecutive_failures: u32) -> Duration {
    match consecutive_failures {
        0 | 1 => Duration::from_secs(2 * 60),
        2 => Duration::from_secs(10 * 60),
        _ => Duration::from_secs(30 * 60),
    }
}

/// Adaptive mirror order with failure cooldowns and persistent preference.
///
/// When a higher-ranked mirror fails and a fallback mirror succeeds, the working mirror is
/// promoted ahead of the failing mirror and written to `path` so future requests (and later
/// launches) go straight to it instead of stalling on the broken mirror every time. Reserve
/// mirrors (download-only fallbacks like `beatconnect.io`) are never promoted above full mirrors.
/// Mirrors in cooldown are skipped while healthy mirrors remain; if every mirror is in cooldown
/// (e.g. after a brief disconnect), all candidates are tried again, non-blocked and
/// soonest-expiring first.
pub(crate) struct MirrorRouter {
    order: Vec<String>,
    reserve: HashSet<String>,
    health: HashMap<String, MirrorHealth>,
    path: Option<PathBuf>,
}

impl MirrorRouter {
    pub(crate) fn new(defaults: Vec<String>, path: Option<PathBuf>) -> Self {
        Self::new_at(defaults, path, unix_now())
    }

    /// Like `new`, at Unix time `now`: a saved order older than `PREFERENCE_TTL` (or one
    /// without its time, written by an older build) is dropped, so a mirror that only stood in
    /// for a while doesn't stay first for good.
    pub(crate) fn new_at(defaults: Vec<String>, path: Option<PathBuf>, now: u64) -> Self {
        let mut order = Vec::new();
        if let Some(ref p) = path
            && let Ok(text) = std::fs::read_to_string(p)
        {
            let saved = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("saved "))
                .and_then(|s| s.trim().parse::<u64>().ok());
            let fresh = saved.is_some_and(|at| now.saturating_sub(at) < PREFERENCE_TTL.as_secs());
            for line in text.lines().map(str::trim).filter(|_| fresh) {
                if defaults.iter().any(|d| d == line) && !order.iter().any(|o| o == line) {
                    order.push(line.to_string());
                }
            }
        }
        for name in defaults {
            if !order.iter().any(|o| o == &name) {
                order.push(name);
            }
        }
        Self {
            order,
            reserve: HashSet::new(),
            health: HashMap::new(),
            path,
        }
    }

    /// Marks `names` as reserve-only fallbacks: they are never promoted on success and stay
    /// behind full mirrors even if an older saved order file placed them earlier.
    pub(crate) fn with_reserve(mut self, names: impl IntoIterator<Item = &'static str>) -> Self {
        self.reserve = names.into_iter().map(str::to_string).collect();
        self.keep_reserve_last();
        self
    }

    fn keep_reserve_last(&mut self) {
        if self.reserve.is_empty() {
            return;
        }
        let mut primary = Vec::with_capacity(self.order.len());
        let mut reserve = Vec::new();
        for name in self.order.drain(..) {
            if self.reserve.contains(&name) {
                reserve.push(name);
            } else {
                primary.push(name);
            }
        }
        primary.extend(reserve);
        self.order = primary;
    }

    fn rank(&self, name: &str, fallback: usize) -> usize {
        self.order
            .iter()
            .position(|n| n == name)
            .unwrap_or(self.order.len() + fallback)
    }

    fn save(&self) {
        let Some(ref path) = self.path else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut body = format!("saved {}\n", unix_now());
        body.extend(self.order.iter().map(|n| format!("{n}\n")));
        // Written aside and moved over: a crash mid-write never leaves half a file.
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, body).is_ok() && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Indices into `candidates` to try, in priority order: healthy primary mirrors by rank,
    /// then healthy reserve mirrors, then mirrors cooling down after transient/rate-limit
    /// failures (primary before reserve, soonest expiry first), so a set only one of those
    /// has is still found. Mirrors that refused us (403) are left out while any other mirror is
    /// healthy, and come last when none is, so recovery after an offline blip is immediate.
    pub(crate) fn ordered(&self, candidates: &[&str], now: Instant) -> Vec<usize> {
        let mut ready_primary: Vec<usize> = Vec::with_capacity(candidates.len());
        let mut ready_reserve: Vec<usize> = Vec::new();
        let mut cooling_primary: Vec<usize> = Vec::new();
        let mut cooling_reserve: Vec<usize> = Vec::new();
        let mut blocked: Vec<usize> = Vec::new();
        for (i, &name) in candidates.iter().enumerate() {
            let is_reserve = self.reserve.contains(name);
            match self.health.get(name) {
                Some(h) if h.in_cooldown(now) && h.blocked => blocked.push(i),
                Some(h) if h.in_cooldown(now) => {
                    if is_reserve {
                        cooling_reserve.push(i);
                    } else {
                        cooling_primary.push(i);
                    }
                }
                _ => {
                    if is_reserve {
                        ready_reserve.push(i);
                    } else {
                        ready_primary.push(i);
                    }
                }
            }
        }
        ready_primary.sort_by_key(|&i| self.rank(candidates[i], i));
        ready_reserve.sort_by_key(|&i| self.rank(candidates[i], i));
        let expiry = |i: usize| {
            (
                self.health
                    .get(candidates[i])
                    .and_then(|h| h.cooldown_until),
                self.rank(candidates[i], i),
            )
        };
        cooling_primary.sort_by_key(|&i| expiry(i));
        cooling_reserve.sort_by_key(|&i| expiry(i));
        blocked.sort_by_key(|&i| expiry(i));
        let none_healthy = ready_primary.is_empty() && ready_reserve.is_empty();
        ready_primary.extend(ready_reserve);
        ready_primary.extend(cooling_primary);
        ready_primary.extend(cooling_reserve);
        if none_healthy {
            ready_primary.extend(blocked);
        }
        ready_primary
    }

    /// Records a mirror failure (not 404/410, which only mean the mirror lacks one set).
    pub(crate) fn record_failure(&mut self, name: &str, kind: FailureKind, now: Instant) {
        let entry = self.health.entry(name.to_string()).or_default();
        match kind {
            FailureKind::Blocked => {
                if !entry.blocked {
                    entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
                }
                entry.blocked = true;
                entry.cooldown_until = Some(now + BLOCKED_COOLDOWN);
                if !self.reserve.contains(name)
                    && let Some(pos) = self.order.iter().position(|n| n == name)
                {
                    let primary_end = self
                        .order
                        .iter()
                        .position(|n| self.reserve.contains(n))
                        .unwrap_or(self.order.len());
                    if pos + 1 < primary_end {
                        let item = self.order.remove(pos);
                        self.order.insert(primary_end - 1, item);
                        self.save();
                    }
                }
            }
            FailureKind::RateLimited => {
                if !entry.in_cooldown(now) {
                    entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
                    let wait =
                        RATE_LIMITED_COOLDOWN.max(transient_cooldown(entry.consecutive_failures));
                    entry.cooldown_until = Some(now + wait);
                }
            }
            FailureKind::Transient => {
                // Parallel requests failing during the same outage wave count as one failure so
                // a single hiccup doesn't immediately escalate to the maximum cooldown.
                if !entry.in_cooldown(now) {
                    entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
                    let wait = transient_cooldown(entry.consecutive_failures);
                    entry.cooldown_until = Some(now + wait);
                }
            }
        }
    }

    /// Records a successful reply from `name`. Clears its health penalty; if a primary mirror
    /// ranked ahead of `name` is currently unhealthy, promotes `name` immediately ahead of the
    /// first unhealthy mirror (leaving healthy mirrors above it untouched) and persists the new
    /// order. Reserve mirrors are never promoted.
    pub(crate) fn record_success(&mut self, name: &str, now: Instant) {
        if let Some(entry) = self.health.get_mut(name) {
            entry.consecutive_failures = 0;
            entry.cooldown_until = None;
            entry.blocked = false;
        }
        if self.reserve.contains(name) {
            return;
        }
        let Some(pos) = self.order.iter().position(|n| n == name) else {
            return;
        };
        if pos == 0 {
            return;
        }
        if let Some(target) = self.order[..pos]
            .iter()
            .position(|higher| self.health.get(higher).is_some_and(|h| h.unhealthy(now)))
        {
            let item = self.order.remove(pos);
            self.order.insert(target, item);
            self.save();
        }
    }

    #[cfg(test)]
    pub(crate) fn order(&self) -> &[String] {
        &self.order
    }
}

/// How long a learned mirror order is kept across launches before the default order is tried
/// again (a mirror that stood in during an outage shouldn't stay first for good).
const PREFERENCE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

pub(super) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether this thread's router has `name` cooling down now (tests).
#[cfg(test)]
pub(crate) fn mirror_cooling(name: &str) -> bool {
    router()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .health
        .get(name)
        .is_some_and(|h| h.in_cooldown(Instant::now()))
}

#[cfg(not(test))]
pub(super) fn router() -> &'static Mutex<MirrorRouter> {
    static ROUTER: std::sync::OnceLock<Mutex<MirrorRouter>> = std::sync::OnceLock::new();
    ROUTER.get_or_init(|| {
        let path = crate::config::cache_dir().map(|d| d.join("mirror-order"));
        Mutex::new(
            MirrorRouter::new(default_mirror_order(), path)
                .with_reserve(EXTRA_DOWNLOAD_MIRRORS.iter().map(|(n, _)| *n)),
        )
    })
}

/// Tests run in parallel threads: each gets its own router (and never touches the player's
/// cache directory), so one test's failing mirror can't reorder another's.
#[cfg(test)]
pub(super) fn router() -> &'static Mutex<MirrorRouter> {
    thread_local! {
        static ROUTER: &'static Mutex<MirrorRouter> =
            Box::leak(Box::new(Mutex::new(
                MirrorRouter::new(default_mirror_order(), None)
                    .with_reserve(EXTRA_DOWNLOAD_MIRRORS.iter().map(|(n, _)| *n)),
            )));
    }
    ROUTER.with(|r| *r)
}

pub(super) fn ordered_full_mirrors() -> Vec<usize> {
    let names: [&str; MIRRORS.len()] = std::array::from_fn(|i| MIRRORS[i].name);
    router()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now())
}

pub(super) fn ordered_download_mirrors() -> Vec<(&'static str, &'static str)> {
    let all: Vec<(&'static str, &'static str)> = MIRRORS
        .iter()
        .map(|m| (m.name, m.download))
        .chain(EXTRA_DOWNLOAD_MIRRORS.iter().copied())
        .collect();
    let names: Vec<&str> = all.iter().map(|(n, _)| *n).collect();
    let indices = router()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now());
    indices.into_iter().map(|i| all[i]).collect()
}

pub(super) fn record_mirror_success(name: &str) {
    if is_known_mirror(name) {
        router()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_success(name, Instant::now());
    }
}

pub(super) fn record_mirror_failure(name: &str, kind: FailureKind) {
    if is_known_mirror(name) {
        router()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_failure(name, kind, Instant::now());
    }
}

pub(super) fn classify_ureq_error(e: &ureq::Error) -> Option<FailureKind> {
    match e {
        ureq::Error::StatusCode(404 | 410) => None,
        ureq::Error::StatusCode(403) => Some(FailureKind::Blocked),
        ureq::Error::StatusCode(429) => Some(FailureKind::RateLimited),
        _ => Some(FailureKind::Transient),
    }
}
