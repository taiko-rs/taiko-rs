use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use taiko_proto::mapping::{self, DocSnapshot, Line, MapOp, MapUp, Obj, Sequenced, SnapshotData};

use super::chart::{Chart, HitObject, TimingPoint};
use super::history::Command;
use super::state::Editor;
use crate::tko::gimmick::Gimmick;
use serde_json::Value;

/// Minimum interval in ms between ops sent during a drag.
pub const DRAG_SEND_MS: f64 = 50.0;

pub mod connect;
pub mod session;

pub fn obj(o: &HitObject) -> Obj {
    Obj {
        id: o.id,
        line: o.file_line(),
        fake: o.fake,
        group: o.group,
    }
}

fn object(o: &Obj) -> Result<HitObject, String> {
    let mut h = HitObject::parse(&o.line)
        .filter(|_| o.id != 0)
        .ok_or_else(|| format!("unreadable object {:?}", o.line))?;
    h.id = o.id;
    h.fake = o.fake;
    h.group = o.group;
    Ok(h)
}

fn line(p: &TimingPoint) -> Line {
    Line {
        id: p.id,
        line: p.file_line(),
    }
}

fn point(l: &Line) -> Result<TimingPoint, String> {
    let mut p = TimingPoint::parse(&l.line)
        .filter(|_| l.id != 0)
        .ok_or_else(|| format!("unreadable timing line {:?}", l.line))?;
    p.id = l.id;
    Ok(p)
}

fn objects(l: &[Obj]) -> Result<Vec<HitObject>, String> {
    l.iter().map(object).collect()
}

fn points(l: &[Line]) -> Result<Vec<TimingPoint>, String> {
    l.iter().map(point).collect()
}

fn gimmick(json: &str) -> Result<Box<Gimmick>, String> {
    serde_json::from_str(json).map_err(|e| format!("unreadable gimmick: {e}"))
}

pub fn to_wire(cmd: &Command) -> MapOp {
    match cmd {
        Command::InsertObjects(l) => MapOp::InsertObjects(l.iter().map(obj).collect()),
        Command::RemoveObjects(l) => MapOp::RemoveObjects(l.iter().map(obj).collect()),
        Command::EditObjects { before, after } => MapOp::EditObjects {
            before: before.iter().map(obj).collect(),
            after: after.iter().map(obj).collect(),
        },
        Command::InsertTiming(l) => MapOp::InsertTiming(l.iter().map(line).collect()),
        Command::RemoveTiming(l) => MapOp::RemoveTiming(l.iter().map(line).collect()),
        Command::EditTiming { before, after } => MapOp::EditTiming {
            before: before.iter().map(line).collect(),
            after: after.iter().map(line).collect(),
        },
        Command::Gimmick { before, after } => MapOp::Gimmick {
            before: serde_json::to_string(&**before).unwrap_or_default(),
            after: serde_json::to_string(&**after).unwrap_or_default(),
        },
        Command::SetKey {
            section,
            key,
            before,
            after,
        } => MapOp::SetKey {
            section: (*section).into(),
            key: (*key).into(),
            before: before.clone(),
            after: after.clone(),
        },
        Command::Composite(l) => MapOp::Composite(l.iter().map(to_wire).collect()),
    }
}

pub fn from_wire(op: &MapOp) -> Result<Command, String> {
    Ok(match op {
        MapOp::InsertObjects(l) => Command::InsertObjects(objects(l)?),
        MapOp::RemoveObjects(l) => Command::RemoveObjects(objects(l)?),
        MapOp::EditObjects { before, after } => Command::EditObjects {
            before: objects(before)?,
            after: objects(after)?,
        },
        MapOp::InsertTiming(l) => Command::InsertTiming(points(l)?),
        MapOp::RemoveTiming(l) => Command::RemoveTiming(points(l)?),
        MapOp::EditTiming { before, after } => Command::EditTiming {
            before: points(before)?,
            after: points(after)?,
        },
        MapOp::Gimmick { before, after } => Command::Gimmick {
            before: gimmick(before)?,
            after: gimmick(after)?,
        },
        MapOp::SetKey {
            section,
            key,
            before,
            after,
        } => {
            let (section, key) = mapping::known_key(section, key)
                .ok_or_else(|| format!("{section}/{key} isn't a setting an op may change"))?;
            Command::SetKey {
                section,
                key,
                before: before.clone(),
                after: after.clone(),
            }
        }
        MapOp::Composite(l) => {
            Command::Composite(l.iter().map(from_wire).collect::<Result<_, _>>()?)
        }
    })
}

pub fn apply_tolerant(cmd: &Command, c: &mut Chart) {
    match cmd {
        Command::InsertObjects(l) => {
            for o in l {
                if c.object(o.id).is_none() {
                    c.insert_object(o.clone());
                }
            }
        }
        Command::InsertTiming(l) => {
            for p in l {
                if c.timing_point(p.id).is_none() {
                    c.insert_timing(p.clone());
                }
            }
        }
        Command::Composite(l) => l.iter().for_each(|x| apply_tolerant(x, c)),
        Command::Gimmick { before, after } => {
            // Convert plain charts to .tko even when an edit changes nothing else (`make_tko_shared`).
            let made = c.gimmick.is_none();
            let now = c.gimmick.clone().unwrap_or_default();
            if let Some(g) = merged_gimmick(&now, before, after, false).or(made.then_some(now)) {
                c.gimmick = Some(g);
                c.dirty = true;
            }
        }
        other => other.apply(c),
    }
}

/// Three-way merges `before -> after` onto `now`; `theirs_win` preserves `now` on conflicts, returning `None` if unchanged.
pub fn merged_gimmick(
    now: &Gimmick,
    before: &Gimmick,
    after: &Gimmick,
    theirs_win: bool,
) -> Option<Gimmick> {
    if before == after {
        return None;
    }
    if now == before {
        return Some(after.clone());
    }
    let value = |g: &Gimmick| serde_json::to_value(g).ok();
    let (Some(n), Some(b), Some(a)) = (value(now), value(before), value(after)) else {
        return (!theirs_win).then(|| after.clone());
    };
    let mut g: Gimmick = serde_json::from_value(merge3(n, &b, &a, theirs_win)).ok()?;
    g.sanitize();
    (g != *now).then_some(g)
}

fn merge3(now: Value, before: &Value, after: &Value, theirs_win: bool) -> Value {
    if before == after {
        return now;
    }
    if now == *before {
        return after.clone();
    }
    if now == *after {
        return now;
    }
    match (now, before, after) {
        (Value::Object(mut n), Value::Object(b), Value::Object(a)) => {
            let keys: std::collections::BTreeSet<&String> = b.keys().chain(a.keys()).collect();
            for k in keys {
                match (b.get(k), a.get(k)) {
                    (None, None) => {}
                    (x, y) if x == y => {}
                    (Some(x), None) => {
                        if !(theirs_win && n.get(k).is_some_and(|v| v != x)) {
                            n.remove(k);
                        }
                    }
                    (x, Some(y)) => {
                        let merged = match n.remove(k) {
                            // Treat concurrent key creation as starting from an empty container.
                            Some(cur) => {
                                let empty = match y {
                                    Value::Object(_) => Value::Object(Default::default()),
                                    Value::Array(_) => Value::Array(Vec::new()),
                                    _ => Value::Null,
                                };
                                merge3(cur, x.unwrap_or(&empty), y, theirs_win)
                            }
                            None if theirs_win && x.is_some() => continue,
                            None => y.clone(),
                        };
                        n.insert(k.clone(), merged);
                    }
                }
            }
            Value::Object(n)
        }
        (Value::Array(n), Value::Array(b), Value::Array(a))
            if n.len() == b.len() && b.len() == a.len() =>
        {
            Value::Array(
                n.into_iter()
                    .zip(b.iter().zip(a))
                    .map(|(n, (b, a))| merge3(n, b, a, theirs_win))
                    .collect(),
            )
        }
        (Value::Array(mut n), Value::Array(b), Value::Array(a)) if keyframes(b, a, &n) => {
            n.retain(|x| a.contains(x) || !b.contains(x));
            for x in a.iter().filter(|x| !b.contains(x)) {
                if !n.contains(x) {
                    n.push(x.clone());
                }
            }
            let time = |x: &Value| x.get("t").and_then(Value::as_f64).unwrap_or(0.0);
            n.sort_by(|x, y| time(x).total_cmp(&time(y)));
            let mut out: Vec<Value> = Vec::with_capacity(n.len());
            for x in n {
                match out.last_mut() {
                    Some(last) if time(last) == time(&x) => {
                        if a.contains(&x) != theirs_win {
                            *last = x;
                        }
                    }
                    _ => out.push(x),
                }
            }
            Value::Array(out)
        }
        (now, _, after) => {
            if theirs_win {
                now
            } else {
                after.clone()
            }
        }
    }
}

fn keyframes(b: &[Value], a: &[Value], n: &[Value]) -> bool {
    let key = |x: &Value| x.get("t").is_some_and(Value::is_number);
    let all = b.iter().chain(a).chain(n);
    all.clone().next().is_some() && all.into_iter().all(key)
}

fn same_object(a: &HitObject, b: &HitObject) -> bool {
    a.fake == b.fake && a.group == b.group && a.to_line("") == b.to_line("")
}

/// Applies only the parts of `cmd` whose preconditions still match `c`; returns `None` if nothing applied.
pub fn apply_guarded(cmd: &Command, c: &mut Chart) -> Option<Command> {
    let made = match cmd {
        Command::InsertObjects(l) => kept(
            l.iter()
                .filter(|o| c.object(o.id).is_none())
                .cloned()
                .collect(),
        )
        .map(Command::InsertObjects),
        Command::RemoveObjects(l) => kept(
            l.iter()
                .filter(|o| c.object(o.id).is_some_and(|now| same_object(now, o)))
                .cloned()
                .collect(),
        )
        .map(Command::RemoveObjects),
        Command::EditObjects { before, after } => {
            let (mut b, mut a) = (Vec::new(), Vec::new());
            for x in after {
                let Some(was) = before.iter().find(|o| o.id == x.id) else {
                    continue;
                };
                if c.object(x.id).is_some_and(|now| same_object(now, was)) {
                    b.push(was.clone());
                    a.push(x.clone());
                }
            }
            kept(a).map(|after| Command::EditObjects { before: b, after })
        }
        Command::InsertTiming(l) => kept(
            l.iter()
                .filter(|p| c.timing_point(p.id).is_none())
                .cloned()
                .collect(),
        )
        .map(Command::InsertTiming),
        Command::RemoveTiming(l) => kept(
            l.iter()
                .filter(|p| c.timing_point(p.id).is_some_and(|now| !now.differs_from(p)))
                .cloned()
                .collect(),
        )
        .map(Command::RemoveTiming),
        Command::EditTiming { before, after } => {
            let (mut b, mut a) = (Vec::new(), Vec::new());
            for x in after {
                let Some(was) = before.iter().find(|p| p.id == x.id) else {
                    continue;
                };
                if c.timing_point(x.id)
                    .is_some_and(|now| !now.differs_from(was))
                {
                    b.push(was.clone());
                    a.push(x.clone());
                }
            }
            kept(a).map(|after| Command::EditTiming { before: b, after })
        }
        Command::Gimmick { before, after } => {
            let now = c.gimmick.clone().unwrap_or_default();
            merged_gimmick(&now, before, after, true).map(|g| Command::Gimmick {
                before: Box::new(now.clone()),
                after: Box::new(g),
            })
        }
        Command::SetKey {
            section,
            key,
            before,
            ..
        } => (c.get_key(section, key) == *before).then(|| cmd.clone()),
        Command::Composite(l) => {
            // Apply sequentially so later composite parts see earlier mutations.
            let parts: Vec<Command> = l.iter().filter_map(|x| apply_guarded(x, c)).collect();
            return kept(parts).map(Command::Composite);
        }
    };
    if let Some(m) = &made {
        m.apply(c);
    }
    made
}

fn kept<T>(v: Vec<T>) -> Option<Vec<T>> {
    (!v.is_empty()).then_some(v)
}

pub fn red_part(cmd: &Command) -> Option<Command> {
    let reds = |l: &[TimingPoint]| -> Option<Vec<TimingPoint>> {
        let v: Vec<_> = l.iter().filter(|p| p.is_red()).cloned().collect();
        (!v.is_empty()).then_some(v)
    };
    match cmd {
        Command::InsertTiming(l) => reds(l).map(Command::InsertTiming),
        Command::RemoveTiming(l) => reds(l).map(Command::RemoveTiming),
        Command::EditTiming { before, after } => {
            let red: HashSet<u64> = before
                .iter()
                .chain(after)
                .filter(|p| p.is_red())
                .map(|p| p.id)
                .collect();
            let pick = |l: &[TimingPoint]| -> Vec<TimingPoint> {
                l.iter().filter(|p| red.contains(&p.id)).cloned().collect()
            };
            (!red.is_empty()).then(|| Command::EditTiming {
                before: pick(before),
                after: pick(after),
            })
        }
        Command::Composite(l) => {
            let v: Vec<Command> = l.iter().filter_map(red_part).collect();
            (!v.is_empty()).then_some(Command::Composite(v))
        }
        _ => None,
    }
}

fn taken_ids(cmd: &Command, out: &mut Vec<u64>) {
    match cmd {
        Command::InsertObjects(l) => out.extend(l.iter().map(|o| o.id)),
        Command::InsertTiming(l) => out.extend(l.iter().map(|p| p.id)),
        Command::Composite(l) => l.iter().for_each(|x| taken_ids(x, out)),
        _ => {}
    }
}

fn inserted(cmd: &Command, out: &mut Vec<u64>) {
    match cmd {
        Command::InsertObjects(l) => out.extend(l.iter().map(|o| o.id)),
        Command::Composite(l) => l.iter().for_each(|x| inserted(x, out)),
        _ => {}
    }
}

/// Builds a session snapshot for `(name, text)` files, sharing ids for identical red lines across difficulties.
pub fn host_snapshot(files: &[(String, String)]) -> Result<SnapshotData, String> {
    let mut next = 1u64;
    let mut shared: HashMap<String, u64> = HashMap::new();
    let mut docs = Vec::new();
    for (diff, (name, text)) in files.iter().enumerate() {
        let chart = Chart::parse_file(text)?;
        let mut used = HashSet::new();
        let mut timing_ids = Vec::new();
        for p in &chart.timing {
            let same = p
                .is_red()
                .then(|| shared.get(&p.to_line("")).copied())
                .flatten();
            let id = match same {
                Some(id) if used.insert(id) => id,
                _ => {
                    let id = next;
                    next += 1;
                    used.insert(id);
                    if p.is_red() {
                        shared.entry(p.to_line("")).or_insert(id);
                    }
                    id
                }
            };
            timing_ids.push(id);
        }
        let object_ids: Vec<u64> = (0..chart.objects.len() as u64).map(|i| next + i).collect();
        next += chart.objects.len() as u64;
        docs.push(DocSnapshot {
            diff: diff as u32,
            name: name.clone(),
            text: text.clone(),
            timing_ids,
            object_ids,
            authors: Vec::new(),
        });
    }
    if next >= 1 << mapping::EPOCH_SHIFT {
        return Err("the map set is too big for a session".into());
    }
    Ok(SnapshotData { docs })
}

fn load(d: &DocSnapshot) -> Result<Chart, String> {
    let mut c = Chart::parse_file(&d.text)?;
    c.set_ids(&d.timing_ids, &d.object_ids)?;
    Ok(c)
}

type ObjectKey = (String, bool, Option<u16>);

fn object_key(o: &HitObject) -> ObjectKey {
    (o.to_line(""), o.fake, o.group)
}

fn doc_snapshot(diff: u32, name: &str, c: &Chart) -> Result<DocSnapshot, String> {
    let text = c.to_text()?;
    let read = Chart::parse_file(&text)?;
    let mut timing: HashMap<String, VecDeque<u64>> = HashMap::new();
    for p in &c.timing {
        timing.entry(p.to_line("")).or_default().push_back(p.id);
    }
    let mut objects: HashMap<ObjectKey, VecDeque<u64>> = HashMap::new();
    for o in &c.objects {
        objects.entry(object_key(o)).or_default().push_back(o.id);
    }
    let lost = || format!("difficulty {name} doesn't read back as it is");
    let timing_ids = read
        .timing
        .iter()
        .map(|p| timing.get_mut(&p.to_line("")).and_then(VecDeque::pop_front))
        .collect::<Option<Vec<u64>>>()
        .ok_or_else(lost)?;
    let object_ids = read
        .objects
        .iter()
        .map(|o| {
            objects
                .get_mut(&object_key(o))
                .and_then(VecDeque::pop_front)
        })
        .collect::<Option<Vec<u64>>>()
        .ok_or_else(lost)?;
    Ok(DocSnapshot {
        diff,
        name: name.to_string(),
        text,
        timing_ids,
        object_ids,
        authors: Vec::new(),
    })
}

struct Pending {
    client_seq: u64,
    diff: Option<u32>,
    cmd: Command,
    sent: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OutOfStep;

pub struct Sync {
    me: u32,
    epoch: u32,
    open: u32,
    docs: BTreeMap<u32, Chart>,
    names: BTreeMap<u32, String>,
    pending: VecDeque<Pending>,
    next_client_seq: u64,
    last_seq: u64,
    authors: BTreeMap<(u32, u64), u32>,
    last_send: f64,
}

impl Sync {
    /// Joins at `seq` as participant `me` on `epoch`, opening difficulty `open`.
    pub fn join(
        data: &SnapshotData,
        seq: u64,
        me: u32,
        epoch: u32,
        open: u32,
        path: PathBuf,
    ) -> Result<(Sync, Editor), String> {
        let mut s = Sync {
            me,
            epoch,
            open,
            docs: BTreeMap::new(),
            names: BTreeMap::new(),
            pending: VecDeque::new(),
            next_client_seq: 1,
            last_seq: seq,
            authors: BTreeMap::new(),
            last_send: f64::NEG_INFINITY,
        };
        s.load(data)?;
        let mut local = s
            .docs
            .get(&open)
            .ok_or("no such difficulty in the session")?
            .clone();
        // Start past any id already present in this epoch's range in case the epoch was reused.
        let held = data
            .docs
            .iter()
            .flat_map(|d| d.object_ids.iter().chain(&d.timing_ids))
            .copied();
        local.set_next_id(s.past_ours(mapping::first_id(epoch), held));
        let mut ed = Editor::new(local, path);
        ed.history.share();
        Ok((s, ed))
    }

    fn load(&mut self, data: &SnapshotData) -> Result<(), String> {
        let mut docs = BTreeMap::new();
        let mut names = BTreeMap::new();
        let mut authors = BTreeMap::new();
        for d in &data.docs {
            docs.insert(d.diff, load(d)?);
            names.insert(d.diff, d.name.clone());
            authors.extend(d.authors.iter().map(|&(id, who)| ((d.diff, id), who)));
        }
        self.docs = docs;
        self.names = names;
        self.authors = authors;
        Ok(())
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    fn past_ours(&self, next: u64, ids: impl Iterator<Item = u64>) -> u64 {
        let range = mapping::first_id(self.epoch)..mapping::first_id(self.epoch.saturating_add(1));
        ids.filter(|id| range.contains(id))
            .map(|id| id + 1)
            .fold(next, u64::max)
    }

    pub fn open(&self) -> u32 {
        self.open
    }

    pub fn author(&self, diff: u32, id: u64) -> Option<u32> {
        self.authors.get(&(diff, id)).copied()
    }

    /// Returns `(participant_id, object_count)` sorted descending by count; unauthored objects count for `host`.
    pub fn credits(&self, diff: u32, chart: &Chart, host: u32) -> Vec<(u32, usize)> {
        let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
        for o in &chart.objects {
            *counts
                .entry(self.author(diff, o.id).unwrap_or(host))
                .or_default() += 1;
        }
        let mut out: Vec<(u32, usize)> = counts.into_iter().collect();
        out.sort_by_key(|&(who, n)| (std::cmp::Reverse(n), who));
        out
    }

    /// Other difficulties with pending edits applied.
    pub fn others(&self) -> impl Iterator<Item = (u32, &str, Chart)> {
        self.docs
            .iter()
            .filter(|(diff, _)| **diff != self.open)
            .map(|(&diff, chart)| {
                let name = self.names.get(&diff).map_or("", String::as_str);
                (diff, name, self.with_pending(diff, chart))
            })
    }

    #[cfg(test)]
    pub fn set_gimmick_for_tests(&mut self, diff: u32, g: crate::tko::gimmick::Gimmick) {
        if let Some(c) = self.docs.get_mut(&diff) {
            c.gimmick = Some(g);
        }
    }

    #[cfg(test)]
    pub fn confirmed(&self, diff: u32) -> Option<&Chart> {
        self.docs.get(&diff)
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    pub fn collect(&mut self, ed: &mut Editor) {
        for cmd in ed.history.take_outgoing() {
            let red = if self.docs.len() > 1 {
                red_part(&cmd)
            } else {
                None
            };
            if red.is_none()
                && let Some(last) = self.pending.back_mut()
                && !last.sent
                && last.diff == Some(self.open)
                && let Some(m) = last.cmd.merged(&cmd)
            {
                last.cmd = m;
                continue;
            }
            let diff = Some(self.open);
            self.push(diff, cmd);
            if let Some(r) = red {
                self.push(None, r);
            }
        }
    }

    fn push(&mut self, diff: Option<u32>, cmd: Command) {
        self.pending.push_back(Pending {
            client_seq: self.next_client_seq,
            diff,
            cmd,
            sent: false,
        });
        self.next_client_seq += 1;
    }

    /// Returns unsent ops; while `dragging`, holds the newest op until `DRAG_SEND_MS` after the last send (`now` in ms).
    pub fn outgoing(&mut self, now: f64, dragging: bool) -> Vec<MapUp> {
        let n = self.pending.len();
        let held = dragging && now - self.last_send < DRAG_SEND_MS;
        let mut out = Vec::new();
        for (i, p) in self.pending.iter_mut().enumerate() {
            if p.sent {
                continue;
            }
            if held && i + 1 == n {
                break;
            }
            p.sent = true;
            out.push(MapUp::Op {
                client_seq: p.client_seq,
                diff: p.diff,
                op: to_wire(&p.cmd),
            });
        }
        if !out.is_empty() {
            self.last_send = now;
        }
        out
    }

    fn touches_open(&self, diff: Option<u32>) -> bool {
        diff.is_none_or(|d| d == self.open)
    }

    /// Applies a sequenced op in server order; returns `Err(OutOfStep)` on a sequence gap.
    pub fn receive(&mut self, ed: &mut Editor, s: &Sequenced) -> Result<(), OutOfStep> {
        self.collect(ed);
        if s.seq <= self.last_seq {
            return Ok(());
        }
        if s.seq != self.last_seq + 1 {
            return Err(OutOfStep);
        }
        self.last_seq = s.seq;
        // Skip unrecognized ops consistently across peers.
        let cmd = from_wire(&s.op).ok();
        if let Some(cmd) = &cmd {
            // Advance past ids in our epoch range already used by an earlier holder.
            let mut taken = Vec::new();
            taken_ids(cmd, &mut taken);
            let next = self.past_ours(ed.chart.next_id(), taken.into_iter());
            ed.chart.set_next_id(next);
            let mut ids = Vec::new();
            inserted(cmd, &mut ids);
            for (&diff, chart) in &mut self.docs {
                if s.diff.is_some_and(|d| d != diff) {
                    continue;
                }
                apply_tolerant(cmd, chart);
                for &id in &ids {
                    self.authors.entry((diff, id)).or_insert(s.author);
                }
            }
        }
        if s.author == self.me
            && s.epoch == self.epoch
            && let Some(i) = self
                .pending
                .iter()
                .position(|p| p.client_seq == s.client_seq)
        {
            self.pending.remove(i);
            if i == 0 {
                return Ok(());
            }
            self.rebuild(ed);
            return Ok(());
        }
        if !self.touches_open(s.diff) {
            return Ok(());
        }
        let ours_on_top = self.pending.iter().any(|p| self.touches_open(p.diff));
        match &cmd {
            _ if ours_on_top => self.rebuild(ed),
            Some(cmd) => {
                apply_tolerant(cmd, &mut ed.chart);
                Self::refresh(ed);
            }
            None => {}
        }
        Ok(())
    }

    pub fn refused(&mut self, ed: &mut Editor, client_seq: u64) {
        self.collect(ed);
        if let Some(i) = self.pending.iter().position(|p| p.client_seq == client_seq) {
            self.pending.remove(i);
            self.rebuild(ed);
        }
    }

    /// Resynchronizes after reconnect from `data` at `seq`, replaying `tail` and dropping pending ops up to `done`.
    pub fn resync(
        &mut self,
        ed: &mut Editor,
        data: &SnapshotData,
        seq: u64,
        tail: &[Sequenced],
        done: u64,
    ) -> Result<(), String> {
        self.collect(ed);
        self.load(data)?;
        self.last_seq = seq;
        self.pending.retain(|p| p.client_seq > done);
        for p in &mut self.pending {
            p.sent = false;
        }
        for s in tail {
            self.receive(ed, s)
                .map_err(|_| "the server's ops don't follow its snapshot".to_string())?;
        }
        self.rebuild(ed);
        Ok(())
    }

    /// Resumes after reconnect, dropping pending ops up to `done` (`client_seq`) and marking the rest unsent.
    pub fn resumed(&mut self, ed: &mut Editor, done: u64) {
        self.collect(ed);
        self.pending.retain(|p| p.client_seq > done);
        for p in &mut self.pending {
            p.sent = false;
        }
        self.rebuild(ed);
    }

    fn with_pending(&self, diff: u32, chart: &Chart) -> Chart {
        let mut chart = chart.clone();
        for op in self
            .pending
            .iter()
            .filter(|op| op.diff.is_none_or(|d| d == diff))
        {
            apply_tolerant(&op.cmd, &mut chart);
        }
        chart
    }

    fn rebuild(&self, ed: &mut Editor) {
        let Some(base) = self.docs.get(&self.open) else {
            return;
        };
        let next = ed.chart.next_id();
        let mut c = self.with_pending(self.open, base);
        // Preserve our local id allocation range rather than the confirmed chart's.
        c.set_next_id(next);
        ed.chart = c;
        Self::refresh(ed);
    }

    fn refresh(ed: &mut Editor) {
        ed.history.touch();
        // Keep save path as .tko if a peer converted this difficulty.
        if ed.chart.gimmick.is_some() {
            ed.path = super::keyframes::tko_path(&ed.path);
        }
        let chart = &ed.chart;
        ed.selection.retain(|id| chart.object(*id).is_some());
        ed.sync_bookmarks();
    }

    /// Switches to `diff`, returning its chart with pending ops on top, or `None` if already open or missing.
    pub fn switch(&mut self, diff: u32, next_id: u64) -> Option<Chart> {
        if diff == self.open {
            return None;
        }
        let mut c = self.with_pending(diff, self.docs.get(&diff)?);
        self.open = diff;
        c.set_next_id(next_id);
        Some(c)
    }

    /// Confirmed session state snapshot at `last_seq`.
    pub fn snapshot(&self) -> Result<SnapshotData, String> {
        let mut docs = Vec::new();
        for (&diff, c) in &self.docs {
            let name = self.names.get(&diff).map_or("", String::as_str);
            let mut d = doc_snapshot(diff, name, c)?;
            d.authors = c
                .objects
                .iter()
                .filter_map(|o| self.author(diff, o.id).map(|who| (o.id, who)))
                .collect();
            docs.push(d);
        }
        Ok(SnapshotData { docs })
    }
}

#[cfg(test)]
mod tests;
