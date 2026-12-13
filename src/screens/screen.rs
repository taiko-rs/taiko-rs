use std::any::Any;

use crate::*;

pub(crate) struct Frame<'a> {
    pub(crate) now: Instant,
    pub(crate) preview_target: Option<usize>,
    pub(crate) lobby_host: bool,
    pub(crate) size_label: &'a str,
    pub(crate) lobby_download: Option<(String, Option<f32>)>,
    pub(crate) visual_offset: f64,
    pub(crate) hidden: hud::Parts,
    pub(crate) on_menu: bool,
    pub(crate) dt: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Key<'a> {
    pub(crate) code: KeyCode,
    pub(crate) repeat: bool,
    pub(crate) text: Option<&'a str>,
    pub(crate) at: Instant,
    pub(crate) window: Option<&'a Window>,
}

pub(crate) trait Screen: Any + Send {
    #[cfg(test)]
    fn name(&self) -> &'static str;
    fn activity(&self) -> &'static str;
    fn presence(&self, state: &State) -> Option<(String, String)>;
    fn presence_first(&self) -> bool {
        false
    }
    fn background_dim(&self) -> Option<f32> {
        None
    }
    fn top_bar(&self) -> bool {
        false
    }
    fn calibrating(&self) -> bool {
        false
    }
    fn dims_background(&self) -> bool {
        false
    }
    fn closes_main_menu(&self) -> bool {
        false
    }
    fn drags(&self) -> bool {
        false
    }
    fn area_editable(&self) -> bool {
        false
    }
    fn wheel_scales_area(&self) -> bool {
        false
    }
    fn editor(&self) -> bool {
        false
    }
    fn chip_from_right(&self) -> Option<f32> {
        None
    }
    fn friends_activity(&self) -> Option<online::Activity> {
        None
    }
    fn takes_every_key(&self) -> bool {
        false
    }
    fn in_song(&self) -> bool {
        false
    }
    fn in_match(&self) -> bool {
        false
    }
    fn map_entry(&self) -> Option<usize> {
        None
    }
    fn key_place(&self) -> Option<keys::Place> {
        None
    }
    fn shows_own_background(&self) -> bool {
        false
    }
    fn opens_score_links(&self) -> bool {
        false
    }
    fn holds_game(&self) -> bool {
        false
    }
    fn back_scene(&self) -> Option<&Scene> {
        None
    }
    fn calibration(&self) -> Option<bool> {
        None
    }
    fn watching(&self) -> bool {
        false
    }
    fn watched_map(&self) -> Option<usize> {
        None
    }
    fn spectating(&self) -> bool {
        false
    }
    fn loads_song(&self) -> bool {
        false
    }
    fn song_play(&self) -> Option<(usize, Option<f64>)> {
        None
    }
    fn song_play_end(&self) -> Option<f64> {
        None
    }
    fn select_screen(&self) -> bool {
        false
    }
    fn settings(&self) -> bool {
        false
    }
    fn room_lobby(&self) -> bool {
        false
    }
    fn in_room(&self) -> bool {
        false
    }
    fn over_lobby(&self) -> bool {
        false
    }
    fn song_select(&self) -> bool {
        false
    }
    fn map_from_song_select(&self) -> bool {
        false
    }
    fn tab(&self) -> Option<usize> {
        None
    }
    fn previews_remote(&self) -> bool {
        false
    }
    fn idle_allowed(&self) -> bool {
        false
    }
    fn update_corner(&self) -> bool {
        false
    }
    fn account_corner(&self) -> bool {
        false
    }
    fn menu_screen(&self) -> Option<u8> {
        None
    }
    fn keeps_preset_keys(&self) -> bool {
        false
    }
    fn finger_scrolls(&self) -> bool {
        false
    }
    fn allows_settings(&self) -> bool {
        false
    }
    fn covers_social_tab(&self) -> bool {
        false
    }
    fn typing(&self) -> bool {
        false
    }
    #[cfg(test)]
    fn loading(&self) -> bool {
        false
    }
    fn key(&mut self, state: &mut State, key: Key);
    fn pointer_moved(&mut self, _state: &mut State, _x: f64, _y: f64) -> Option<CursorIcon> {
        None
    }
    fn mouse_button(&mut self, _state: &mut State, _pressed: bool) -> bool {
        false
    }
    fn draw(&mut self, state: &mut State, canvas: &mut Canvas, frame: &Frame) -> Option<Scene>;
}

// Placeholder kept in State::scene while the active screen borrows State via with_screen.
struct Shadow {
    #[cfg(test)]
    name: &'static str,
    activity: &'static str,
    presence: Option<(String, String)>,
    presence_first: bool,
    background_dim: Option<f32>,
    top_bar: bool,
    calibrating: bool,
    dims_background: bool,
    closes_main_menu: bool,
    drags: bool,
    area_editable: bool,
    wheel_scales_area: bool,
    covers_social_tab: bool,
    over_lobby: bool,
    in_room: bool,
    room_lobby: bool,
    settings: bool,
    watching: bool,
    watched_map: Option<usize>,
    spectating: bool,
    loads_song: bool,
    song_play: Option<(usize, Option<f64>)>,
    song_play_end: Option<f64>,
    select_screen: bool,
    holds_game: bool,
    calibration: Option<bool>,
    map_entry: Option<usize>,
    key_place: Option<keys::Place>,
    shows_own_background: bool,
    opens_score_links: bool,
    in_song: bool,
    in_match: bool,
    song_select: bool,
    map_from_song_select: bool,
    allows_settings: bool,
    tab: Option<usize>,
    previews_remote: bool,
    idle_allowed: bool,
    update_corner: bool,
    account_corner: bool,
    menu_screen: Option<u8>,
    keeps_preset_keys: bool,
    finger_scrolls: bool,
    typing: bool,
    editor: bool,
    chip_from_right: Option<f32>,
    friends_activity: Option<online::Activity>,
    takes_every_key: bool,
    #[cfg(test)]
    loading: bool,
}

impl Shadow {
    fn of(screen: &dyn Screen, state: &State) -> Shadow {
        Shadow {
            #[cfg(test)]
            name: screen.name(),
            activity: screen.activity(),
            presence: state
                .presence_due()
                .then(|| screen.presence(state))
                .flatten(),
            presence_first: screen.presence_first(),
            background_dim: screen.background_dim(),
            top_bar: screen.top_bar(),
            calibrating: screen.calibrating(),
            dims_background: screen.dims_background(),
            closes_main_menu: screen.closes_main_menu(),
            drags: screen.drags(),
            area_editable: screen.area_editable(),
            wheel_scales_area: screen.wheel_scales_area(),
            covers_social_tab: screen.covers_social_tab(),
            over_lobby: screen.over_lobby(),
            in_room: screen.in_room(),
            room_lobby: screen.room_lobby(),
            settings: screen.settings(),
            watching: screen.watching(),
            watched_map: screen.watched_map(),
            spectating: screen.spectating(),
            loads_song: screen.loads_song(),
            song_play: screen.song_play(),
            song_play_end: screen.song_play_end(),
            select_screen: screen.select_screen(),
            holds_game: screen.holds_game(),
            calibration: screen.calibration(),
            map_entry: screen.map_entry(),
            key_place: screen.key_place(),
            shows_own_background: screen.shows_own_background(),
            opens_score_links: screen.opens_score_links(),
            in_song: screen.in_song(),
            in_match: screen.in_match(),
            song_select: screen.song_select(),
            map_from_song_select: screen.map_from_song_select(),
            allows_settings: screen.allows_settings(),
            tab: screen.tab(),
            previews_remote: screen.previews_remote(),
            idle_allowed: screen.idle_allowed(),
            update_corner: screen.update_corner(),
            account_corner: screen.account_corner(),
            menu_screen: screen.menu_screen(),
            keeps_preset_keys: screen.keeps_preset_keys(),
            finger_scrolls: screen.finger_scrolls(),
            typing: screen.typing(),
            editor: screen.editor(),
            chip_from_right: screen.chip_from_right(),
            friends_activity: screen.friends_activity(),
            takes_every_key: screen.takes_every_key(),
            #[cfg(test)]
            loading: screen.loading(),
        }
    }
}

impl Screen for Shadow {
    #[cfg(test)]
    fn name(&self) -> &'static str {
        self.name
    }
    fn activity(&self) -> &'static str {
        self.activity
    }
    fn presence(&self, _: &State) -> Option<(String, String)> {
        self.presence.clone()
    }
    fn presence_first(&self) -> bool {
        self.presence_first
    }
    fn background_dim(&self) -> Option<f32> {
        self.background_dim
    }
    fn top_bar(&self) -> bool {
        self.top_bar
    }
    fn calibrating(&self) -> bool {
        self.calibrating
    }
    fn dims_background(&self) -> bool {
        self.dims_background
    }
    fn closes_main_menu(&self) -> bool {
        self.closes_main_menu
    }
    fn drags(&self) -> bool {
        self.drags
    }
    fn area_editable(&self) -> bool {
        self.area_editable
    }
    fn wheel_scales_area(&self) -> bool {
        self.wheel_scales_area
    }
    fn covers_social_tab(&self) -> bool {
        self.covers_social_tab
    }
    fn over_lobby(&self) -> bool {
        self.over_lobby
    }
    fn in_room(&self) -> bool {
        self.in_room
    }
    fn room_lobby(&self) -> bool {
        self.room_lobby
    }
    fn settings(&self) -> bool {
        self.settings
    }
    fn watching(&self) -> bool {
        self.watching
    }
    fn watched_map(&self) -> Option<usize> {
        self.watched_map
    }
    fn spectating(&self) -> bool {
        self.spectating
    }
    fn loads_song(&self) -> bool {
        self.loads_song
    }
    fn song_play(&self) -> Option<(usize, Option<f64>)> {
        self.song_play
    }
    fn song_play_end(&self) -> Option<f64> {
        self.song_play_end
    }
    fn select_screen(&self) -> bool {
        self.select_screen
    }
    fn holds_game(&self) -> bool {
        self.holds_game
    }
    fn calibration(&self) -> Option<bool> {
        self.calibration
    }
    fn map_entry(&self) -> Option<usize> {
        self.map_entry
    }
    fn key_place(&self) -> Option<keys::Place> {
        self.key_place
    }
    fn shows_own_background(&self) -> bool {
        self.shows_own_background
    }
    fn opens_score_links(&self) -> bool {
        self.opens_score_links
    }
    fn in_song(&self) -> bool {
        self.in_song
    }
    fn in_match(&self) -> bool {
        self.in_match
    }
    fn song_select(&self) -> bool {
        self.song_select
    }
    fn map_from_song_select(&self) -> bool {
        self.map_from_song_select
    }
    fn allows_settings(&self) -> bool {
        self.allows_settings
    }
    fn tab(&self) -> Option<usize> {
        self.tab
    }
    fn previews_remote(&self) -> bool {
        self.previews_remote
    }
    fn idle_allowed(&self) -> bool {
        self.idle_allowed
    }
    fn update_corner(&self) -> bool {
        self.update_corner
    }
    fn account_corner(&self) -> bool {
        self.account_corner
    }
    fn menu_screen(&self) -> Option<u8> {
        self.menu_screen
    }
    fn keeps_preset_keys(&self) -> bool {
        self.keeps_preset_keys
    }
    fn finger_scrolls(&self) -> bool {
        self.finger_scrolls
    }
    fn typing(&self) -> bool {
        self.typing
    }
    fn editor(&self) -> bool {
        self.editor
    }
    fn chip_from_right(&self) -> Option<f32> {
        self.chip_from_right
    }
    fn friends_activity(&self) -> Option<online::Activity> {
        self.friends_activity.clone()
    }
    fn takes_every_key(&self) -> bool {
        self.takes_every_key
    }
    #[cfg(test)]
    fn loading(&self) -> bool {
        self.loading
    }
    fn key(&mut self, _: &mut State, _: Key) {}
    fn draw(&mut self, _: &mut State, _: &mut Canvas, _: &Frame) -> Option<Scene> {
        None
    }
}

fn is_shadow(screen: &dyn Screen) -> bool {
    let any: &dyn Any = screen;
    any.is::<Shadow>()
}

pub(crate) type SceneKind = std::any::TypeId;

pub(crate) struct Scene(Box<dyn Screen>);

impl std::ops::Deref for Scene {
    type Target = dyn Screen;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl std::ops::DerefMut for Scene {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut()
    }
}

impl Scene {
    pub(crate) fn new(screen: impl Screen) -> Self {
        Self(Box::new(screen))
    }

    pub(crate) fn kind(&self) -> SceneKind {
        let any: &dyn Any = self.0.as_ref();
        any.type_id()
    }

    pub(crate) fn plays_song(&self) -> bool {
        self.0.holds_game() && self.0.calibration().is_none()
    }

    pub(crate) fn is_play(&self) -> bool {
        self.0.song_play().is_some()
    }

    pub(crate) fn is_select(&self) -> bool {
        self.0.select_screen()
    }

    pub(crate) fn screen_is<T: Screen>(&self) -> bool {
        let any: &dyn Any = self.0.as_ref();
        any.is::<T>()
    }

    pub(crate) fn screen_as<T: Screen>(&self) -> Option<&T> {
        let any: &dyn Any = self.0.as_ref();
        any.downcast_ref::<T>()
    }

    pub(crate) fn screen_mut<T: Screen>(&mut self) -> Option<&mut T> {
        let any: &mut dyn Any = self.0.as_mut();
        any.downcast_mut::<T>()
    }

    pub(crate) fn take_screen<T: Screen>(&mut self) -> Option<Box<T>> {
        if !self.screen_is::<T>() {
            return None;
        }
        let Scene(screen) = std::mem::replace(self, SongSelect::scene());
        let screen: Box<dyn Any> = screen;
        screen.downcast::<T>().ok()
    }
}

impl State {
    pub(crate) fn with_screen<R>(
        &mut self,
        f: impl FnOnce(&mut dyn Screen, &mut State) -> R,
    ) -> Option<R> {
        if is_shadow(self.scene.0.as_ref()) {
            return None;
        }
        let shadow = Shadow::of(self.scene.0.as_ref(), self);
        let mut screen = std::mem::replace(&mut self.scene, Scene::new(shadow));
        let out = f(screen.0.as_mut(), self);
        if is_shadow(self.scene.0.as_ref()) {
            self.scene = screen;
        }
        Some(out)
    }

    pub(crate) fn screen_key(&mut self, key: Key) -> bool {
        self.with_screen(|s, state| s.key(state, key)).is_some()
    }

    pub(crate) fn draw_screen(&mut self, canvas: &mut Canvas, frame: &Frame) -> Option<Scene> {
        self.with_screen(|s, state| s.draw(state, canvas, frame))
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn a_screen_that_said_itself_in_a_room_still_does() {
        let mut s = layout_tests::state();
        s.mp = Some(layout_tests::session(false));
        s.open_editor_home();
        let own = s.scene.presence(&s);
        assert!(own.is_some(), "the front door is up");
        assert_eq!(s.presence_text(), own);
    }

    #[test]
    fn a_shadow_works_out_its_presence_only_when_the_status_is_checked() {
        let mut s = layout_tests::state();
        s.mp = Some(layout_tests::session(false));
        s.open_editor_home();
        let own = s.scene.presence(&s);
        assert!(own.is_some(), "the front door is up");
        let shadow = |s: &State| super::Shadow::of(&*s.scene, s);
        s.presence_at = None;
        assert_eq!(shadow(&s).presence, own);
        s.presence_at = Some(std::time::Instant::now());
        assert_eq!(shadow(&s).presence, None);
    }

    #[test]
    fn a_match_shows_its_maps_pictures() {
        let mut s = layout_tests::state();
        s.library = vec![layout_tests::entry(0, 0, true)];
        let mut room = layout_tests::session(false);
        room.map_entry = Some(0);
        s.mp = Some(room);
        s.scene = screens::mp_play::MpPlay::scene(0, false, None, false);
        let folder = s.library[0].path.parent().map(std::path::Path::to_path_buf);
        assert!(folder.is_some());
        assert_eq!(s.picture_dir(), folder);
    }

    #[test]
    fn going_between_two_moved_screens_is_a_change_of_screen() {
        let mut s = layout_tests::state();
        s.cfg.animations = true;
        let mut at = Instant::now();
        s.build_frame(&mut Canvas::default(), at, 853.3);
        s.open_layout_editor();
        for _ in 0..20 {
            at += Duration::from_millis(50);
            s.build_frame(&mut Canvas::default(), at, 853.3);
        }
        assert!(
            s.scene
                .screen_mut::<screens::layout_edit::LayoutEdit>()
                .is_some()
        );
        assert_eq!(s.screen_fade, None, "the first screen has faded in");
        s.open_hud_editor();
        at += Duration::from_millis(50);
        s.build_frame(&mut Canvas::default(), at, 853.3);
        assert!(
            s.scene
                .screen_mut::<screens::hud_editor::HudEdit>()
                .is_some()
        );
        assert_eq!(s.scene_since, at, "its animations start now");
        assert!(s.screen_fade.is_some(), "the second one fades in");
    }

    const MOVED: &[&str] = &[
        "CalibrateDone",
        "VideoEdit",
        "LayoutEdit",
        "HudEdit",
        "EditorHome",
        "Preview",
        "Download",
        "MpMenu",
        "MpResults",
        "MpWait",
        "Lobby",
        "Results",
        "Settings",
        "Calibrate",
        "MpPlay",
        "Watch",
        "Spectate",
        "Loading",
        "Editor",
        "Play",
        "Select",
    ];

    #[test]
    fn moved_screens_stay_out_of_lib() {
        let lib = include_str!("../lib.rs");
        for name in MOVED {
            let variant = ["Scene::", *name].concat();
            let named: Vec<&str> = lib.lines().filter(|l| l.contains(&variant)).collect();
            assert!(named.is_empty(), "lib.rs names {variant}: {named:?}");
            // Variant with fields is on its own line; "Activity::Lobby {" belongs to another enum.
            let field = [*name, " {"].concat();
            let declared = lib.lines().any(|l| l.trim_start().starts_with(&field));
            assert!(!declared, "lib.rs declares {field}");
        }
    }
}
