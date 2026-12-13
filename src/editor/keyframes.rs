use std::path::{Path, PathBuf};

use super::history::Command;
use super::state::Editor;
use crate::tko::gimmick::{FieldProp, Gimmick, NoteProp};
use crate::tko::scroll::MAX_SPEED;
use crate::tko::track::{Ease, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Field(FieldProp),
    Group(usize, NoteProp),
    Scroll,
}

impl Subject {
    pub fn default_value(self) -> f64 {
        match self {
            Subject::Field(p) => p.default_value(),
            Subject::Group(_, p) => p.default_value(),
            Subject::Scroll => 1.0,
        }
    }

    pub fn range(self) -> (f64, f64) {
        match self {
            Subject::Field(p) => p.range(),
            Subject::Group(_, p) => p.range(),
            Subject::Scroll => (-MAX_SPEED, MAX_SPEED),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Subject::Field(p) => p.name(),
            Subject::Group(_, p) => p.name(),
            Subject::Scroll => tr!("scroll"),
        }
    }

    pub fn min_span(self) -> f64 {
        match self {
            Subject::Field(FieldProp::X | FieldProp::Y)
            | Subject::Group(_, NoteProp::Dx | NoteProp::Dy) => 100.0,
            Subject::Field(FieldProp::Rotation) => 90.0,
            Subject::Scroll => 2.0,
            _ => 1.0,
        }
    }
}

impl Editor {
    pub fn is_tko(&self) -> bool {
        self.chart.gimmick.is_some()
    }

    pub fn gimmick(&self) -> Option<&Gimmick> {
        self.chart.gimmick.as_ref()
    }

    /// Edits the gimmick (`drag` folds consecutive steps into one undo entry); returns `false` if unchanged or not `.tko`.
    pub fn edit_gimmick(&mut self, drag: bool, f: impl FnOnce(&mut Gimmick)) -> bool {
        let Some(before) = self.chart.gimmick.clone() else {
            return false;
        };
        let mut after = before.clone();
        f(&mut after);
        after.sanitize();
        if after == before {
            return false;
        }
        let cmd = Command::Gimmick {
            before: Box::new(before),
            after: Box::new(after),
        };
        if drag {
            self.history.run_drag(&mut self.chart, cmd);
        } else {
            self.history.run(&mut self.chart, cmd);
        }
        true
    }

    pub(crate) fn edit_gimmick_and_fakes(
        &mut self,
        f: impl FnOnce(&mut Gimmick),
        group: impl Fn(&super::chart::HitObject) -> Option<Option<u16>>,
    ) -> bool {
        let Some(before) = self.chart.gimmick.clone() else {
            return false;
        };
        let mut after = before.clone();
        f(&mut after);
        after.sanitize();
        let (mut b, mut a) = (Vec::new(), Vec::new());
        for o in self.chart.objects.iter().filter(|o| o.fake) {
            if let Some(to) = group(o)
                && to != o.group
            {
                let mut n = o.clone();
                n.group = to;
                b.push(o.clone());
                a.push(n);
            }
        }
        let mut steps = Vec::new();
        if after != before {
            steps.push(Command::Gimmick {
                before: Box::new(before),
                after: Box::new(after),
            });
        }
        if !b.is_empty() {
            steps.push(Command::EditObjects {
                before: b,
                after: a,
            });
        }
        if steps.is_empty() {
            return false;
        }
        self.history.run(&mut self.chart, Command::Composite(steps));
        true
    }

    pub fn track_of(&self, s: Subject) -> Option<&crate::tko::track::Track> {
        let g = self.gimmick()?;
        match s {
            Subject::Field(p) => g.field_track(p),
            Subject::Group(i, p) => g.groups.get(i)?.track(p),
            Subject::Scroll => (!g.scroll.is_empty()).then_some(&g.scroll),
        }
    }

    pub fn value_of(&self, s: Subject, t: f64) -> f64 {
        self.track_of(s)
            .map_or(s.default_value(), |tr| tr.value(t, s.default_value()))
    }

    pub fn key(&mut self, s: Subject, key: Key, drag: bool) -> bool {
        self.edit_gimmick(drag, |g| match s {
            Subject::Field(p) => g.key_field(p, key),
            Subject::Group(i, p) => g.key_note(i, p, key),
            Subject::Scroll => {
                g.scroll.set(Key {
                    v: key.v.clamp(-MAX_SPEED, MAX_SPEED),
                    ..key
                });
            }
        })
    }

    pub fn move_key(&mut self, s: Subject, index: usize, key: Key, drag: bool) -> bool {
        self.edit_gimmick(drag, |g| {
            let track = match s {
                Subject::Field(p) => g.field_track_mut(p),
                Subject::Group(i, p) => match g.groups.get_mut(i) {
                    Some(group) => group.track_mut(p),
                    None => return,
                },
                Subject::Scroll => &mut g.scroll,
            };
            track.remove(index);
            let (lo, hi) = s.range();
            track.set(Key {
                v: key.v.clamp(lo, hi),
                ..key
            });
        })
    }

    pub fn paste_keys(&mut self, s: Subject, keys: &[Key], at: f64) -> bool {
        let Some(first) = keys.first().map(|k| k.t) else {
            return false;
        };
        let (lo, hi) = s.range();
        self.edit_gimmick(false, |g| {
            let track = match s {
                Subject::Field(p) => g.field_track_mut(p),
                Subject::Group(i, p) => match g.groups.get_mut(i) {
                    Some(group) => group.track_mut(p),
                    None => return,
                },
                Subject::Scroll => &mut g.scroll,
            };
            for k in keys {
                let t = at + (k.t - first);
                if t >= 0.0 && t.is_finite() && k.v.is_finite() {
                    track.set(Key {
                        t,
                        v: k.v.clamp(lo, hi),
                        ease: k.ease,
                    });
                }
            }
        })
    }

    /// Shifts `picked` keys in `base` by `dt` ms / `dv` (`keep` duplicates instead of moving); returns new track indices.
    #[allow(clippy::too_many_arguments)]
    pub fn shift_keys(
        &mut self,
        s: Subject,
        base: &[Key],
        picked: &[usize],
        dt: f64,
        dv: f64,
        keep: bool,
        drag: bool,
    ) -> Vec<usize> {
        let (lo, hi) = s.range();
        let first = picked
            .iter()
            .filter_map(|&i| base.get(i).map(|k| k.t))
            .fold(f64::INFINITY, f64::min);
        let dt = if first.is_finite() {
            dt.max(-first)
        } else {
            dt
        };
        let moved: Vec<Key> = picked
            .iter()
            .filter_map(|&i| base.get(i))
            .map(|k| Key {
                t: k.t + dt,
                v: (k.v + dv).clamp(lo, hi),
                ease: k.ease,
            })
            .filter(|k| k.t.is_finite() && k.v.is_finite())
            .collect();
        self.edit_gimmick(drag, |g| {
            let Some(track) = track_mut(g, s) else { return };
            track.keys.clear();
            for (i, k) in base.iter().enumerate() {
                if keep || !picked.contains(&i) {
                    track.set(*k);
                }
            }
            for k in &moved {
                track.set(*k);
            }
        });
        self.key_indices(s, &moved)
    }

    pub fn key_indices(&self, s: Subject, keys: &[Key]) -> Vec<usize> {
        let Some(tr) = self.track_of(s) else {
            return Vec::new();
        };
        let mut at: Vec<usize> = keys.iter().filter_map(|k| tr.near(k.t, 1e-6)).collect();
        at.sort_unstable();
        at.dedup();
        at
    }

    pub fn edit_keys(&mut self, s: Subject, picked: &[usize], f: impl Fn(Key) -> Key) -> bool {
        let (lo, hi) = s.range();
        self.edit_gimmick(false, |g| {
            let Some(track) = track_mut(g, s) else { return };
            let changed: Vec<Key> = picked
                .iter()
                .filter_map(|&i| track.keys.get(i).copied())
                .map(&f)
                .collect();
            let mut gone: Vec<usize> = picked.to_vec();
            gone.sort_unstable();
            gone.dedup();
            for &i in gone.iter().rev() {
                track.remove(i);
            }
            for k in changed {
                if k.t.is_finite() && k.v.is_finite() {
                    track.set(Key {
                        t: k.t.max(0.0),
                        v: k.v.clamp(lo, hi),
                        ..k
                    });
                }
            }
        })
    }

    pub fn remove_keys(&mut self, s: Subject, picked: &[usize]) -> bool {
        let mut gone: Vec<usize> = picked.to_vec();
        gone.sort_unstable();
        gone.dedup();
        self.edit_gimmick(false, |g| {
            let Some(track) = track_mut(g, s) else { return };
            for &i in gone.iter().rev() {
                track.remove(i);
            }
        })
    }

    pub fn remove_key(&mut self, s: Subject, index: usize) -> bool {
        self.edit_gimmick(false, |g| {
            match s {
                Subject::Field(p) => g.field_track_mut(p).remove(index),
                Subject::Group(i, p) => g
                    .groups
                    .get_mut(i)
                    .and_then(|gr| gr.track_mut(p).remove(index)),
                Subject::Scroll => g.scroll.remove(index),
            };
        })
    }

    pub fn add_group_from_selection(&mut self) -> Result<usize, String> {
        self.group_selection("Group", false, |_, _| {})
    }

    pub fn delete_group(&mut self, i: usize) -> bool {
        use crate::tko::graph::{Kind, Target};
        let k = i as u16 + 1;
        let refit = move |o: &super::chart::HitObject| match o.group {
            Some(n) if n == k => Some(Some(0)),
            Some(n) if n > k => Some(Some(n - 1)),
            _ => None,
        };
        self.edit_gimmick_and_fakes(
            |g| {
                if i >= g.groups.len() {
                    return;
                }
                g.groups.remove(i);
                let k = i as u16 + 1;
                g.clips
                    .retain(|c| !(c.what.starts_with("notes.") && c.group == k));
                for c in &mut g.clips {
                    if c.what.starts_with("notes.") && c.group > k {
                        c.group -= 1;
                    }
                }
                for n in &mut g.graph.nodes {
                    // 256.0 sentinel prevents deleted-group triggers from firing (0 matches all notes).
                    if matches!(n.kind, Kind::OnNoteReach | Kind::OnHit | Kind::OnMiss)
                        && let Some(p) = n.p.first_mut()
                    {
                        let k = k as f64;
                        if *p == k {
                            *p = 256.0;
                        } else if *p > k {
                            *p -= 1.0;
                        }
                    }
                    match n.target {
                        Some(Target::Group(gi, _)) if gi == i => n.target = None,
                        Some(Target::Group(gi, p)) if gi > i => {
                            n.target = Some(Target::Group(gi - 1, p))
                        }
                        _ => {}
                    }
                }
            },
            refit,
        )
    }

    pub fn select_group(&mut self, i: usize) {
        if self.gimmick().and_then(|g| g.groups.get(i)).is_none() {
            return;
        }
        self.selection = self
            .chart
            .objects
            .iter()
            .filter(|o| self.group_holds(i, o))
            .map(|o| o.id)
            .collect();
    }

    /// Writes a `.tko` copy beside the `.osu` and switches the editor to it.
    pub fn make_tko(&mut self) -> Result<PathBuf, String> {
        if self.is_tko() {
            return Err(tr!("already a .tko").into());
        }
        let path = self.path.with_extension("tko");
        if path.exists() {
            return Err(tr!("{} already exists", path.display()));
        }
        let version = self
            .chart
            .get_key("Metadata", "Version")
            .unwrap_or_else(|| "Gimmick".into());
        self.chart
            .set_key("Metadata", "Version", &format!("{version} (tko)"));
        self.chart.gimmick = Some(Gimmick::default());
        self.chart.dirty = true;
        if let Err(e) = self.chart.save(&path, false) {
            self.chart.gimmick = None;
            self.chart.set_key("Metadata", "Version", &version);
            return Err(e);
        }
        self.path = path.clone();
        self.named = super::state::named_by(&self.chart);
        self.history.mark_saved();
        Ok(path)
    }

    /// Converts a shared collab chart to `.tko` via a history command so peers stay in sync.
    pub fn make_tko_shared(&mut self) -> Result<PathBuf, String> {
        if self.is_tko() {
            return Err(tr!("already a .tko").into());
        }
        let empty = Box::new(Gimmick::default());
        self.history.run(
            &mut self.chart,
            Command::Gimmick {
                before: empty.clone(),
                after: empty,
            },
        );
        self.path = tko_path(&self.path);
        Ok(self.path.clone())
    }

    pub fn key_here(&mut self, s: Subject, t: f64, ease: Ease) -> bool {
        let v = self.value_of(s, t);
        self.key(s, Key { t, v, ease }, false)
    }
}

fn track_mut(g: &mut Gimmick, s: Subject) -> Option<&mut crate::tko::track::Track> {
    match s {
        Subject::Field(p) => Some(g.field_track_mut(p)),
        Subject::Group(i, p) => g.groups.get_mut(i).map(|group| group.track_mut(p)),
        Subject::Scroll => Some(&mut g.scroll),
    }
}

pub fn tko_path(path: &Path) -> PathBuf {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("tko"))
    {
        path.to_path_buf()
    } else {
        path.with_extension("tko")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::chart::{Chart, tests::MAP};
    use std::path::PathBuf;

    fn tko_editor() -> Editor {
        let mut e = Editor::new(Chart::parse(MAP), PathBuf::from("t.osu"));
        e.chart.gimmick = Some(Gimmick::default());
        e
    }

    fn key(t: f64, v: f64) -> Key {
        Key {
            t,
            v,
            ease: Ease::Linear,
        }
    }

    #[test]
    fn deleting_a_group_leaves_the_clips_and_nodes_of_the_others_on_them() {
        use crate::tko::clips::{Clip, Target as ClipTarget};
        use crate::tko::gimmick::Group;
        use crate::tko::graph::{Kind, Target};
        let mut e = tko_editor();
        e.edit_gimmick(false, |g| {
            for i in 0..3 {
                g.groups.push(Group {
                    name: format!("G{i}"),
                    notes: vec![1000.0 * (i + 1) as f64],
                    ..Group::default()
                });
            }
            for gi in [1, 2] {
                g.clips.push(Clip::new(
                    ClipTarget::Notes(Some(gi), NoteProp::Dx),
                    0.0,
                    500.0,
                ));
            }
        });
        let on2 = e.add_node(Kind::Pulse, 0.0, 0.0).unwrap();
        e.set_node_target(on2, Some(Target::Group(2, NoteProp::Dy)));
        let hit2 = e.add_node(Kind::OnHit, 0.0, 0.0).unwrap();
        e.set_node_param(hit2, 0, 3.0);
        assert!(e.delete_group(1));
        let g = e.gimmick().unwrap();
        assert_eq!(g.clips.len(), 1);
        assert_eq!(g.clips[0].group, 2);
        assert_eq!(
            e.node(on2).unwrap().target,
            Some(Target::Group(1, NoteProp::Dy))
        );
        assert_eq!(e.node(hit2).unwrap().p[0], 2.0);
    }

    #[test]
    fn a_plain_osu_has_no_gimmick_to_edit() {
        let mut e = Editor::new(Chart::parse(MAP), PathBuf::from("t.osu"));
        assert!(!e.is_tko());
        assert!(!e.key(Subject::Field(FieldProp::Zoom), key(0.0, 2.0), false));
        assert!(e.add_group_from_selection().is_err());
    }

    #[test]
    fn keys_are_added_moved_removed_and_undone() {
        let mut e = tko_editor();
        let zoom = Subject::Field(FieldProp::Zoom);
        assert!(e.key(zoom, key(1000.0, 1.0), false));
        assert!(e.key(zoom, key(2000.0, 2.0), false));
        assert_eq!(e.value_of(zoom, 1500.0), 1.5);
        assert!(e.move_key(zoom, 1, key(3000.0, 3.0), false));
        assert_eq!(e.value_of(zoom, 2000.0), 2.0);
        assert!(e.remove_key(zoom, 0));
        assert_eq!(e.track_of(zoom).unwrap().keys.len(), 1);
        assert!(e.undo() && e.undo() && e.undo());
        assert_eq!(e.track_of(zoom).unwrap().keys.len(), 1);
        assert!(e.undo());
        assert!(e.track_of(zoom).is_none());
    }

    #[test]
    fn keys_picked_move_together_and_give_back_a_key_they_pass_over() {
        let mut e = tko_editor();
        let zoom = Subject::Field(FieldProp::Zoom);
        for (t, v) in [(1000.0, 1.0), (2000.0, 2.0), (3000.0, 1.5), (4000.0, 1.0)] {
            e.key(zoom, key(t, v), false);
        }
        let base = e.track_of(zoom).unwrap().keys.clone();
        let at = e.shift_keys(zoom, &base, &[0, 1], 1000.0, 0.0, false, true);
        let times: Vec<f64> = e.track_of(zoom).unwrap().keys.iter().map(|k| k.t).collect();
        assert_eq!(times, [2000.0, 3000.0, 4000.0]);
        assert_eq!(
            e.track_of(zoom).unwrap().keys[1].v,
            2.0,
            "the moved key wins"
        );
        assert_eq!(at, [0, 1]);
        let at = e.shift_keys(zoom, &base, &[0, 1], 1500.0, 0.5, false, true);
        e.end_drag();
        let keys = e.track_of(zoom).unwrap().keys.clone();
        let times: Vec<f64> = keys.iter().map(|k| k.t).collect();
        assert_eq!(times, [2500.0, 3000.0, 3500.0, 4000.0]);
        assert_eq!(keys[1].v, 1.5, "the key passed over is back");
        assert_eq!((keys[0].v, keys[2].v), (1.5, 2.5));
        assert_eq!(at, [0, 2]);
        assert!(e.undo());
        assert_eq!(e.track_of(zoom).unwrap().keys, base);
        e.shift_keys(zoom, &base, &[0, 1], -5000.0, 0.0, true, false);
        let times: Vec<f64> = e.track_of(zoom).unwrap().keys.iter().map(|k| k.t).collect();
        assert_eq!(times, [0.0, 1000.0, 2000.0, 3000.0, 4000.0]);
        let base = e.track_of(zoom).unwrap().keys.clone();
        assert!(e.edit_keys(zoom, &[1, 3], |k| Key {
            ease: Ease::CubicOut,
            ..k
        }));
        let eases: Vec<Ease> = e
            .track_of(zoom)
            .unwrap()
            .keys
            .iter()
            .map(|k| k.ease)
            .collect();
        assert_eq!(eases[1], Ease::CubicOut);
        assert_eq!(eases[3], Ease::CubicOut);
        assert_eq!(eases[2], base[2].ease);
        assert!(e.remove_keys(zoom, &[3, 1, 3]));
        let times: Vec<f64> = e.track_of(zoom).unwrap().keys.iter().map(|k| k.t).collect();
        assert_eq!(times, [0.0, 2000.0, 4000.0]);
        assert!(e.undo());
        assert_eq!(e.track_of(zoom).unwrap().keys.len(), 5);
    }

    #[test]
    fn a_drag_of_a_key_is_one_undo_step() {
        let mut e = tko_editor();
        let rot = Subject::Field(FieldProp::Rotation);
        e.key(rot, key(1000.0, 0.0), false);
        for i in 1..=5 {
            assert!(e.move_key(rot, 0, key(1000.0 + 10.0 * i as f64, 5.0 * i as f64), true));
        }
        e.end_drag();
        assert_eq!(e.track_of(rot).unwrap().keys[0].t, 1050.0);
        assert!(e.undo());
        assert_eq!(e.track_of(rot).unwrap().keys[0].t, 1000.0);
    }

    #[test]
    fn a_key_is_held_inside_what_its_property_allows() {
        let mut e = tko_editor();
        e.key(Subject::Field(FieldProp::Zoom), key(0.0, 50.0), false);
        assert_eq!(e.value_of(Subject::Field(FieldProp::Zoom), 0.0), 8.0);
    }

    #[test]
    fn a_group_takes_the_selected_notes_and_selects_them_back() {
        let mut e = tko_editor();
        assert!(e.add_group_from_selection().is_err());
        let ids: Vec<u64> = e.chart.objects.iter().take(3).map(|o| o.id).collect();
        e.selection = ids.iter().copied().collect();
        let i = e.add_group_from_selection().unwrap();
        assert_eq!(e.gimmick().unwrap().groups[i].notes.len(), 3);
        e.selection.clear();
        e.select_group(i);
        assert_eq!(e.selection.len(), 3);
        let sub = Subject::Group(i, NoteProp::Opacity);
        e.key(sub, key(0.0, 1.0), false);
        e.key(sub, key(1000.0, 0.0), false);
        assert_eq!(e.value_of(sub, 500.0), 0.5);
        assert!(e.delete_group(i));
        assert!(e.gimmick().unwrap().groups.is_empty());
        assert!(e.undo());
        assert_eq!(e.gimmick().unwrap().groups.len(), 1);
    }

    #[test]
    fn making_a_tko_writes_a_new_file_and_leaves_the_osu_alone() {
        let dir = std::env::temp_dir().join(format!("taiko-rs-tko-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let osu = dir.join("Artist - Title (Mapper) [Oni].osu");
        std::fs::write(&osu, MAP).unwrap();
        let mut e = Editor::open(osu.clone()).unwrap();
        let path = e.make_tko().unwrap();
        assert_eq!(path.extension().unwrap(), "tko");
        assert!(e.make_tko().is_err());
        e.key(
            Subject::Field(FieldProp::Rotation),
            key(1000.0, 90.0),
            false,
        );
        e.save().unwrap();
        let (osu_now, tko) = (
            std::fs::read_to_string(&osu).unwrap(),
            std::fs::read_to_string(&path).unwrap(),
        );
        let reopened = Editor::open(path.clone()).unwrap();
        let game_reads = crate::beatmap::load(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(osu_now, MAP, "the .osu is untouched");
        assert!(
            tko.contains(&format!("TkoVersion: {}", crate::tko::TKO_VERSION))
                && tko.contains("[Gimmick]")
        );
        assert!(tko.contains("[Oni (tko)]") || tko.contains("Version:Oni (tko)"));
        assert_eq!(
            reopened.value_of(Subject::Field(FieldProp::Rotation), 1000.0),
            90.0
        );
        assert!(!reopened.modified());
        let map = game_reads.unwrap();
        assert_eq!(map.meta.tko_version, crate::tko::TKO_VERSION);
        assert!(map.gimmick.is_some());
    }
}
