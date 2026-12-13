pub(super) struct Section {
    pub(super) label: String,
    pub(super) colour: Option<u32>,
    pub(super) groups: std::ops::Range<usize>,
}

pub(super) struct ListLayout<'a> {
    sections: &'a [Section],
    headings: bool,
    song_h: f32,
    heading_h: f32,
    extras: Vec<(usize, f32)>,
    pub(super) tops: Vec<f32>,
    pub(super) total: f32,
}

impl<'a> ListLayout<'a> {
    pub(super) fn new(
        sections: &'a [Section],
        open: &[bool],
        headings: bool,
        (song_h, heading_h): (f32, f32),
        extras: Vec<(usize, f32)>,
    ) -> Self {
        let mut tops = Vec::with_capacity(sections.len());
        let mut y = 0.0;
        for (si, sec) in sections.iter().enumerate() {
            tops.push(y);
            if headings {
                y += heading_h;
            }
            if open[si] {
                y += sec.groups.len() as f32 * song_h;
                y += extras
                    .iter()
                    .filter(|(g, _)| sec.groups.contains(g))
                    .map(|(_, e)| e)
                    .sum::<f32>();
            }
        }
        ListLayout {
            sections,
            headings,
            song_h,
            heading_h,
            extras,
            tops,
            total: y,
        }
    }

    pub(super) fn song_y(&self, si: usize, g: usize) -> f32 {
        let sec = &self.sections[si];
        let head = if self.headings { self.heading_h } else { 0.0 };
        let before: f32 = self
            .extras
            .iter()
            .filter(|(e, _)| sec.groups.contains(e) && *e < g)
            .map(|(_, e)| e)
            .sum();
        self.tops[si] + head + (g - sec.groups.start) as f32 * self.song_h + before
    }

    fn extra(&self, g: usize) -> f32 {
        self.extras
            .iter()
            .find(|(e, _)| *e == g)
            .map_or(0.0, |(_, e)| *e)
    }

    pub(super) fn visible_songs(&self, si: usize, from: f32, to: f32) -> std::ops::Range<usize> {
        let groups = &self.sections[si].groups;
        let ends = |g: usize| self.song_y(si, g) + self.song_h + self.extra(g);
        let (mut lo, mut hi) = (groups.start, groups.end);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if ends(mid) < from {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let first = lo;
        let last = first
            + (first..groups.end)
                .take_while(|&g| self.song_y(si, g) <= to)
                .count();
        first..last
    }

    pub(super) fn sticky_section(&self, open: &[bool], scroll: f32) -> Option<(usize, f32)> {
        if !self.headings || self.sections.is_empty() {
            return None;
        }
        let si = self.tops.partition_point(|&t| t < scroll).checked_sub(1)?;
        if !open[si] || scroll <= self.tops[si] + 0.5 {
            return None;
        }
        let end = self.tops.get(si + 1).copied().unwrap_or(self.total);
        if end <= scroll {
            return None;
        }
        let y_off = (end - scroll - self.heading_h).min(0.0);
        Some((si, y_off))
    }
}
