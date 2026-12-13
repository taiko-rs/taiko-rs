use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::checksums::json_sources;
use super::media::covers_dir;
use super::mirrors::{
    FailureKind, MIRRORS, Mirror, MirrorRouter, SearchStyle, classify_ureq_error,
    ordered_full_mirrors, record_mirror_failure, record_mirror_success, router,
};
use super::types::{Category, Diff, SearchFilter, SetInfo, SortKey};
use super::{USER_AGENT, agent};

#[derive(Deserialize)]
struct ApiSet {
    id: u32,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    creator: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    beatmaps: Vec<ApiMap>,
    #[serde(default)]
    play_count: u64,
    #[serde(default)]
    favourite_count: u64,
    #[serde(default)]
    rating: f32,
    #[serde(default)]
    ranked_date: Option<String>,
    #[serde(default)]
    genre_id: Option<u8>,
    #[serde(default)]
    language_id: Option<u8>,
}

#[derive(Deserialize)]
struct ApiMap {
    #[serde(default)]
    id: u32,
    #[serde(default)]
    version: String,
    #[serde(default)]
    mode_int: Option<u8>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    difficulty_rating: f32,
}

#[derive(Deserialize)]
struct NekohaSearch {
    #[serde(default)]
    beatmapsets: Vec<ApiSet>,
}

/// Converts raw osu! API v2 beatmapset objects into taiko [`SetInfo`] entries and the raw count
/// returned by the mirror (for pagination).
fn collect_taiko_sets(sets: Vec<ApiSet>) -> (Vec<SetInfo>, usize) {
    let count = sets.len();
    let sets = sets
        .into_iter()
        .filter_map(|s| {
            let mut diffs: Vec<Diff> = s
                .beatmaps
                .iter()
                .filter(|b| b.mode_int == Some(1) || b.mode.as_deref() == Some("taiko"))
                .map(|b| Diff {
                    id: b.id,
                    version: b.version.clone(),
                    stars: b.difficulty_rating,
                })
                .collect();
            diffs.sort_by(|a, b| a.stars.total_cmp(&b.stars));
            (!diffs.is_empty()).then_some(SetInfo {
                id: s.id,
                artist: s.artist,
                title: s.title,
                creator: s.creator,
                status: s.status,
                diffs,
                play_count: s.play_count,
                favourite_count: s.favourite_count,
                rating: s.rating,
                ranked_date: s.ranked_date.unwrap_or_default(),
                genre_id: s.genre_id,
                language_id: s.language_id,
                custom: None,
            })
        })
        .collect();
    (sets, count)
}

/// Parses a v2 mirror's search response (a JSON array of osu! API v2 beatmapset objects): the
/// sets with taiko difficulties, and how many sets the reply had.
pub(super) fn parse_sets(json: &str) -> Result<(Vec<SetInfo>, usize), String> {
    let sets: Vec<ApiSet> =
        serde_json::from_str(json).map_err(|e| format!("unexpected reply: {e}"))?;
    Ok(collect_taiko_sets(sets))
}

/// Mirror.nekoha.moe's 1-based page of 100 holding our 50-set `page`, and where in it ours starts.
pub(super) fn nekoha_page(page: usize) -> (usize, usize) {
    let offset = page * PAGE;
    (offset / NEKOHA_PAGE + 1, offset % NEKOHA_PAGE)
}

/// Our 50-set `page` from a search reply: the taiko sets, and how many sets the mirror listed in
/// it (a full page means there may be more). A Nekoha reply is cut to the half that's ours; when
/// it was full there may be more after it.
pub(super) fn parse_page_for(
    json: &str,
    style: SearchStyle,
    page: usize,
) -> Result<(Vec<SetInfo>, usize), String> {
    match style {
        SearchStyle::V2 { .. } => parse_sets(json),
        SearchStyle::Nekoha => {
            let reply: NekohaSearch =
                serde_json::from_str(json).map_err(|e| format!("unexpected reply: {e}"))?;
            let listed = reply.beatmapsets.len();
            let start = nekoha_page(page).1;
            let ours: Vec<ApiSet> = reply
                .beatmapsets
                .into_iter()
                .skip(start)
                .take(PAGE)
                .collect();
            let (sets, count) = collect_taiko_sets(ours);
            // Stands for the reply being full, in our page size.
            let count = if listed >= NEKOHA_PAGE { PAGE } else { count };
            Ok((sets, count))
        }
    }
}

#[cfg(test)]
pub(super) fn parse_sets_for(
    json: &str,
    style: SearchStyle,
) -> Result<(Vec<SetInfo>, usize), String> {
    match style {
        SearchStyle::V2 { .. } => parse_sets(json),
        SearchStyle::Nekoha => {
            let reply: NekohaSearch =
                serde_json::from_str(json).map_err(|e| format!("unexpected reply: {e}"))?;
            Ok(collect_taiko_sets(reply.beatmapsets))
        }
    }
}

/// osu! status integer -> mirror.nekoha.moe's status name.
fn nekoha_status(status: i32) -> Option<&'static str> {
    match status {
        1 => Some("ranked"),
        2 => Some("approved"),
        3 => Some("qualified"),
        4 => Some("loved"),
        0 => Some("pending"),
        -1 => Some("wip"),
        -2 => Some("graveyard"),
        _ => None,
    }
}

/// Sets a search asks each v2 mirror for at a time.
pub const PAGE: usize = 50;
/// Sets `mirror.nekoha.moe/api/search` returns per page.
const NEKOHA_PAGE: usize = 100;

/// Page `page` of one status (or any) from the first mirror in `mirrors` that answers, ordered by
/// `router`. Returns the matching taiko sets and whether that mirror may have another page.
#[allow(clippy::too_many_arguments)]
pub(crate) fn search_status_from(
    agent: &ureq::Agent,
    mirrors: &[Mirror],
    router: &Mutex<MirrorRouter>,
    query: &str,
    status: Option<i32>,
    sort: (SortKey, bool),
    filter: SearchFilter,
    page: usize,
) -> Result<(Vec<SetInfo>, bool), String> {
    let (sort, desc) = sort;
    let names: Vec<&str> = mirrors.iter().map(|m| m.name).collect();
    let mut order = router
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now());
    // When genre or language filtering is active, prefer mirrors that support those query params
    // server-side so the first page already returns matching sets.
    if !filter.is_any() {
        order.sort_by_key(|&idx| {
            !matches!(
                mirrors[idx].search_style,
                SearchStyle::V2 {
                    server_genre_lang: true,
                    ..
                }
            )
        });
    }
    let mut errors = Vec::new();
    for idx in order {
        let m = &mirrors[idx];
        crate::offline::url(m.search)?;
        let (req, page_size, server_filtered) = match m.search_style {
            SearchStyle::V2 {
                query_key,
                amount_key,
                server_sort,
                server_genre_lang,
            } => {
                let mut req = agent
                    .get(m.search)
                    .header("User-Agent", USER_AGENT)
                    .query(query_key, query)
                    .query("mode", "1")
                    .query(amount_key, PAGE.to_string())
                    .query("offset", (page * PAGE).to_string());
                if let Some(st) = status {
                    req = req.query("status", st.to_string());
                }
                if server_genre_lang {
                    if let Some(g) = filter.genre.id() {
                        req = req.query("genre", g.to_string());
                    }
                    if let Some(l) = filter.language.id() {
                        req = req.query("language", l.to_string());
                    }
                }
                if server_sort && let Some(key) = sort.server() {
                    req = req.query(
                        "sort",
                        format!("{key}:{}", if desc { "desc" } else { "asc" }),
                    );
                }
                (req, PAGE, server_genre_lang)
            }
            SearchStyle::Nekoha => {
                // Its pages are always 100 sets: ask for the one holding our 50-set page and
                // keep that half, so the same `page` means the same sets on every mirror.
                let mut req = agent
                    .get(m.search)
                    .header("User-Agent", USER_AGENT)
                    .query("mode", "taiko")
                    .query("page", nekoha_page(page).0.to_string());
                if !query.trim().is_empty() {
                    req = req.query("q", query);
                }
                if let Some(st) = status.and_then(nekoha_status) {
                    req = req.query("status", st);
                }
                if let Some(key) = sort.nekoha() {
                    req = req
                        .query("sort", key)
                        .query("order", if desc { "desc" } else { "asc" });
                }
                (req, PAGE, false)
            }
        };
        let reply = req.call().map_err(|e| {
            let kind = classify_ureq_error(&e).unwrap_or(FailureKind::Transient);
            (e.to_string(), kind)
        });
        let result = reply
            .and_then(|mut r| {
                r.body_mut()
                    .with_config()
                    .limit(64 << 20)
                    .read_to_string()
                    .map_err(|e| (e.to_string(), FailureKind::Transient))
            })
            .and_then(|body| {
                parse_page_for(&body, m.search_style, page).map_err(|e| (e, FailureKind::Transient))
            });
        match result {
            Ok((mut sets, count)) => {
                // An empty page proves little (a mirror ignoring a filter answers that too): it
                // neither promotes the mirror nor clears its penalty.
                if count > 0 {
                    router
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .record_success(m.name, Instant::now());
                }
                if !filter.is_any() && !server_filtered {
                    sets.retain(|s| filter.matches(s));
                }
                return Ok((sets, count >= page_size));
            }
            Err((e, kind)) => {
                router
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .record_failure(m.name, kind, Instant::now());
                errors.push(format!("{}: {e}", m.name));
            }
        }
    }
    Err(errors.join("; "))
}

/// Page `page` of one status (or any) from the first mirror that answers.
fn search_status(
    agent: &ureq::Agent,
    query: &str,
    status: Option<i32>,
    sort: SortKey,
    desc: bool,
    filter: SearchFilter,
    page: usize,
) -> Result<(Vec<SetInfo>, bool), String> {
    crate::offline::internet()?;
    search_status_from(
        agent,
        &MIRRORS,
        router(),
        query,
        status,
        (sort, desc),
        filter,
        page,
    )
}

/// A set's status on osu! ("ranked", "loved", "graveyard"...), from `mirrors` in `router` order;
/// `setstatus::MISSING` when every mirror tried says it doesn't have the set.
pub(crate) fn set_status_from(
    agent: &ureq::Agent,
    mirrors: &[Mirror],
    router: &Mutex<MirrorRouter>,
    set: u32,
) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Set {
        status: String,
    }
    let names: Vec<&str> = mirrors.iter().map(|m| m.name).collect();
    let order = router
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ordered(&names, Instant::now());
    let mut errors = Vec::new();
    let mut not_found = 0;
    // Mirrors that couldn't say (timeouts, 5xx, odd replies): with one of those, "missing" isn't
    // known. A mirror that refuses us (403) is no answer either way and doesn't count.
    let mut unsure = 0;
    for idx in order {
        let m = &mirrors[idx];
        let url = format!("{}{set}", m.set);
        crate::offline::url(&url)?;
        let reply = agent
            .get(&url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| {
                let missing = matches!(e, ureq::Error::StatusCode(404 | 410));
                not_found += usize::from(missing);
                (e.to_string(), classify_ureq_error(&e))
            });
        let result = reply
            .and_then(|mut r| {
                r.body_mut()
                    .read_to_string()
                    .map_err(|e| (e.to_string(), Some(FailureKind::Transient)))
            })
            .and_then(|body| {
                serde_json::from_str::<Set>(&body)
                    .map_err(|e| (e.to_string(), Some(FailureKind::Transient)))
            });
        match result {
            Ok(s) => {
                router
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .record_success(m.name, Instant::now());
                return Ok(s.status);
            }
            Err((e, kind)) => {
                if let Some(kind) = kind {
                    router
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .record_failure(m.name, kind, Instant::now());
                }
                unsure += usize::from(matches!(
                    kind,
                    Some(FailureKind::Transient | FailureKind::RateLimited)
                ));
                errors.push(format!("{}: {e}", m.name));
            }
        }
    }
    // Every mirror that could answer (the ones cooling down included) said it has no such set.
    if not_found > 0 && unsure == 0 {
        return Ok(crate::setstatus::MISSING.to_string());
    }
    Err(errors.join("; "))
}

/// A set's status on osu! ("ranked", "loved", "graveyard"...), from the mirrors; `setstatus::MISSING`
/// when they all say they don't have the set.
pub fn set_status(set: u32) -> Result<String, String> {
    crate::offline::internet()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    set_status_from(&agent, &MIRRORS, router(), set)
}

/// Searches the mirrors for taiko sets matching `query` in `category`, ordered by `sort`
/// (descending if `desc`): page `page` (from 0) of the results. Categories spanning several
/// statuses are fetched per status and merged. Also says whether there may be another page.
pub fn search(
    query: &str,
    category: Category,
    sort: SortKey,
    desc: bool,
    filter: SearchFilter,
    page: usize,
) -> Result<(Vec<SetInfo>, bool), String> {
    let agent = agent();
    // With no text, "relevance" means newest ranked first, as on the website.
    let (sort, desc) = if sort == SortKey::Relevance && query.trim().is_empty() {
        (SortKey::Ranked, true)
    } else {
        (sort, desc)
    };
    let statuses: Vec<Option<i32>> = if category.statuses().is_empty() {
        vec![None]
    } else {
        category.statuses().iter().map(|&s| Some(s)).collect()
    };
    let results: Vec<Result<(Vec<SetInfo>, bool), String>> = std::thread::scope(|s| {
        let handles: Vec<_> = statuses
            .iter()
            .map(|&st| {
                let agent = &agent;
                s.spawn(move || search_status(agent, query, st, sort, desc, filter, page))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("search failed".into())))
            .collect()
    });
    let mut errors = Vec::new();
    let mut sets: Vec<SetInfo> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut more = false;
    for r in results {
        match r {
            Ok((found, has_more)) => {
                more |= has_more;
                sets.extend(found.into_iter().filter(|s| seen.insert(s.id)));
            }
            Err(e) => errors.push(e),
        }
    }
    if sets.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    sort_sets(&mut sets, sort, desc);
    Ok((sets, more))
}

/// The sets loved on the server (`ids`, from its `LovedMaps`) that match `query`, ordered by
/// `sort` (`Relevance`: newest set first). There is no mirror call for many sets at once, so
/// each is asked for on its own, the sets shared out between the two mirrors and paced under
/// their limits, and each answer is kept on disk for `LOVED_FRESH` (a set's details hardly
/// change): only newly loved sets cost a request then. `progress` gets the list so far, and how
/// many sets are done of how many, as they come. Sets no mirror has, or with no taiko
/// difficulty, are left out; it fails only if none could be had.
pub fn loved_here(
    ids: &[u32],
    query: &str,
    sort: SortKey,
    desc: bool,
    progress: &(dyn Fn(Vec<SetInfo>, usize, usize) + Sync),
) -> Result<Vec<SetInfo>, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    // Fetched sets by id (None: no taiko difficulty, so it's never asked again).
    static KNOWN: OnceLock<Mutex<HashMap<u32, Option<SetInfo>>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    let listed = |known: &HashMap<u32, Option<SetInfo>>| {
        let mut sets: Vec<SetInfo> = ids
            .iter()
            .filter_map(|id| known.get(id).cloned().flatten())
            .filter(|set| matches_query(set, query))
            .collect();
        sets.sort_by_key(|s| std::cmp::Reverse(s.id));
        sort_sets(&mut sets, sort, desc);
        sets
    };
    // One load at a time: a search typed while the list loads waits for it, then finds the
    // sets known, instead of asking the mirrors for them all over again.
    static LOADING: Mutex<()> = Mutex::new(());
    let _loading = LOADING.lock().unwrap_or_else(|e| e.into_inner());
    // Newest first, as the list starts out: what comes in mostly goes below what's shown.
    let mut missing: Vec<u32> = {
        let known = known.lock().unwrap();
        ids.iter()
            .copied()
            .filter(|id| !known.contains_key(id))
            .collect()
    };
    missing.sort_unstable_by_key(|&id| std::cmp::Reverse(id));
    let errors = Mutex::new(Vec::new());
    let started = std::time::Instant::now();
    if !missing.is_empty() {
        let agent = agent();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let lanes: Vec<Lane> = (0..MIRRORS.len()).map(|_| Lane::new()).collect();
        let have = ids.len() - missing.len();
        std::thread::scope(|s| {
            for _ in 0..missing.len().min(LOVED_WORKERS) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&id) = missing.get(i) else { break };
                        // Spread across healthy mirrors first.
                        let result = loved_set(&agent, &lanes, i, id);
                        let mut known = known.lock().unwrap();
                        match result {
                            Ok(set) => {
                                known.insert(id, set);
                            }
                            Err(e) => errors.lock().unwrap().push(format!("set {id}: {e}")),
                        }
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        let so_far = listed(&known);
                        drop(known);
                        progress(so_far, have + n, ids.len());
                    }
                });
            }
        });
    }
    let sets = listed(&known.lock().unwrap());
    let errors = errors.into_inner().unwrap();
    if sets.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    if !missing.is_empty() {
        eprintln!(
            "loved here: {} of {} sets looked up (on disk or the mirrors) in {:.1} s, {} not had{}",
            missing.len(),
            ids.len(),
            started.elapsed().as_secs_f32(),
            errors.len(),
            errors
                .first()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default()
        );
    }
    Ok(sets)
}

/// Mirror requests the loved list has under way at once.
const LOVED_WORKERS: usize = 4;
/// Between two requests to the same mirror: osu.direct allows 120 a minute (after a burst of
/// 25), catboy.best 1200 an hour, and the game asks them for other things meanwhile.
const LOVED_PACE: Duration = Duration::from_millis(550);
/// How long a set's details kept on disk are used without asking again.
const LOVED_FRESH: Duration = Duration::from_secs(7 * 24 * 3600);

/// Where the mirrors' answers about loved sets are kept, one file per set.
fn loved_dir() -> PathBuf {
    covers_dir().with_file_name("loved-sets")
}

/// One loved set: from disk while fresh, else from the mirrors (and kept), else from disk however
/// old. None: it has no taiko difficulty.
fn loved_set(
    agent: &ureq::Agent,
    lanes: &[Lane],
    first: usize,
    id: u32,
) -> Result<Option<SetInfo>, String> {
    let file = loved_dir().join(format!("{id}.json"));
    let parse =
        |body: &str| parse_sets(&format!("[{body}]")).map(|(sets, _)| sets.into_iter().next());
    let kept = std::fs::read_to_string(&file).ok();
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < LOVED_FRESH));
    if fresh && let Some(set) = kept.as_deref().and_then(|b| parse(b).ok()) {
        return Ok(set);
    }
    match mirror_set(agent, lanes, first, id) {
        Ok(body) => {
            let set = parse(&body)?;
            let _ = std::fs::create_dir_all(loved_dir());
            let _ = std::fs::write(&file, &body);
            Ok(set)
        }
        Err(e) => kept.as_deref().map(parse).unwrap_or(Err(e)),
    }
}

/// One mirror's share of the loved list: when its next request may go, and whether it has
/// refused us (403) for the rest of this load.
struct Lane {
    next: std::sync::Mutex<std::time::Instant>,
    refused: AtomicBool,
}

impl Lane {
    fn new() -> Lane {
        Lane {
            next: std::sync::Mutex::new(std::time::Instant::now()),
            refused: AtomicBool::new(false),
        }
    }

    /// Waits for this mirror's turn.
    fn wait_turn(&self) {
        let at = {
            let mut next = self.next.lock().unwrap();
            let at = (*next).max(std::time::Instant::now());
            *next = at + LOVED_PACE;
            at
        };
        std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
    }

    /// Holds every request to this mirror back for `pause`.
    fn back_off(&self, pause: Duration) {
        let mut next = self.next.lock().unwrap();
        *next = (*next).max(std::time::Instant::now() + pause);
    }
}

/// A set's details from the first mirror that has them, starting at `first` within the router's
/// healthy mirror order, each request in its mirror's turn (`lanes`). A "too many requests" holds
/// that mirror back a while; a "forbidden" (catboy.best's guard sometimes turns us away) drops it
/// for the rest of the load and marks it blocked in the shared mirror router.
fn mirror_set(
    agent: &ureq::Agent,
    lanes: &[Lane],
    first: usize,
    id: u32,
) -> Result<String, String> {
    crate::offline::internet()?;
    let order = ordered_full_mirrors();
    let mut errors = Vec::new();
    let all_refused = || {
        order
            .iter()
            .all(|&idx| lanes[idx].refused.load(Ordering::Relaxed))
    };
    for k in 0..order.len() {
        let at = order[(first + k) % order.len()];
        let (m, lane) = (&MIRRORS[at], &lanes[at]);
        if lane.refused.load(Ordering::Relaxed) && !all_refused() {
            continue;
        }
        for attempt in 0..3 {
            lane.wait_turn();
            let result = agent
                .get(&format!("{}{id}", m.set))
                .header("User-Agent", USER_AGENT)
                .call()
                .and_then(|mut r| r.body_mut().read_to_string());
            match result {
                Ok(body) => {
                    record_mirror_success(m.name);
                    return Ok(body);
                }
                Err(ureq::Error::StatusCode(429)) if attempt < 2 => {
                    // osu.direct's burst allowance comes back within 5 s.
                    lane.back_off(Duration::from_secs(5));
                }
                Err(e) => {
                    if let Some(kind) = classify_ureq_error(&e) {
                        record_mirror_failure(m.name, kind);
                    }
                    if matches!(e, ureq::Error::StatusCode(403))
                        && !lane.refused.swap(true, Ordering::Relaxed)
                    {
                        eprintln!("loved here: {} refused us (403), asking another", m.name);
                    }
                    errors.push(format!("{}: {e}", m.name));
                    break;
                }
            }
        }
    }
    Err(errors.join("; "))
}

/// Whether every word of `query` is in the set's artist, title, mapper or a difficulty's name
/// (or is its id), ignoring case.
pub(super) fn matches_query(set: &SetInfo, query: &str) -> bool {
    let haystack = std::iter::once(set.artist.as_str())
        .chain([set.title.as_str(), set.creator.as_str()])
        .chain(set.diffs.iter().map(|d| d.version.as_str()))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let id = set.id.to_string();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| word == id || haystack.contains(word))
}

/// Orders merged results (and does the sorts no mirror can do).
pub fn sort_sets(sets: &mut [SetInfo], sort: SortKey, desc: bool) {
    use std::cmp::Ordering;
    let hardest = |s: &SetInfo| s.diffs.last().map(|d| d.stars).unwrap_or(0.0);
    let order = |a: &SetInfo, b: &SetInfo| -> Ordering {
        match sort {
            SortKey::Relevance => Ordering::Equal,
            SortKey::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            SortKey::Artist => a.artist.to_lowercase().cmp(&b.artist.to_lowercase()),
            SortKey::Difficulty => hardest(a).total_cmp(&hardest(b)),
            // Custom sets: by when they were last sent.
            SortKey::Ranked if a.custom.is_some() && b.custom.is_some() => {
                let at = |s: &SetInfo| s.custom.as_ref().map_or(0, |c| c.updated);
                at(a).cmp(&at(b))
            }
            // Unranked sets have no date: they go last either way.
            SortKey::Ranked => match (a.ranked_date.is_empty(), b.ranked_date.is_empty()) {
                (false, false) => a.ranked_date.cmp(&b.ranked_date),
                (x, y) => y.cmp(&x).reverse(),
            },
            SortKey::Rating => a.rating.total_cmp(&b.rating),
            SortKey::Plays => a.play_count.cmp(&b.play_count),
            SortKey::Favourites => a.favourite_count.cmp(&b.favourite_count),
        }
    };
    if sort != SortKey::Relevance {
        sets.sort_by(|a, b| if desc { order(b, a) } else { order(a, b) });
    }
}

/// One osu! set by its set ID, from the first mirror that answers (None: the mirror knows it,
/// but it has no taiko difficulty — the mirrors agree, so the first answer is enough).
pub fn set_by_id(id: u32) -> Result<Option<SetInfo>, String> {
    crate::offline::internet()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut errors = Vec::new();
    for (name, url) in json_sources(id) {
        let reply = crate::offline::url(&url)
            .and_then(|()| {
                agent
                    .get(&url)
                    .header("User-Agent", USER_AGENT)
                    .call()
                    .map_err(|e| e.to_string())
            })
            .and_then(|mut r| r.body_mut().read_to_string().map_err(|e| e.to_string()));
        match reply.and_then(|json| parse_sets(&format!("[{json}]"))) {
            Ok((sets, _)) => match sets.into_iter().find(|s| s.id == id) {
                Some(set) => return Ok(Some(set)),
                None => return Ok(None),
            },
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    Err(errors.join("; "))
}
