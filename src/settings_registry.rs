#[cfg(test)]
use std::borrow::Cow;

use crate::autoplay;
use crate::config::{self, Config};
use crate::lang;
use crate::season;
use crate::settings::{Item, Kind, key_label};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Visibility {
    Always,
    DesktopOnly,
    KrokodilOnly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextEditMode {
    None,
    Value,
    FolderPath,
}

#[derive(Clone, Copy)]
pub enum Binding {
    Bool {
        get: fn(&Config) -> bool,
        set: fn(&mut Config, bool),
    },
    Percent {
        get: fn(&Config) -> f32,
        set: fn(&mut Config, f32),
        round_step: bool,
    },
    Enum {
        value: fn(&Config) -> &'static str,
        step: fn(&mut Config, i32),
        choices: fn(&Config) -> (Vec<String>, Option<usize>),
        pick: fn(&mut Config, usize),
    },
    Custom,
}

pub struct SettingDef {
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: &'static str,
    pub kind: Kind,
    pub label: &'static str,
    pub help: &'static str,
    pub group_heading: Option<&'static str>,
    pub search_words: &'static str,
    pub visibility: Visibility,
    pub searchable_choices: bool,
    pub edit_mode: TextEditMode,
    pub binding: Binding,
}

impl SettingDef {
    fn new(id: &'static str, kind: Kind, label: &'static str, help: &'static str) -> Self {
        Self {
            id,
            kind,
            label,
            help,
            group_heading: None,
            search_words: "",
            visibility: Visibility::Always,
            searchable_choices: false,
            edit_mode: match kind {
                Kind::Value => TextEditMode::Value,
                _ => TextEditMode::None,
            },
            binding: Binding::Custom,
        }
    }

    fn heading(mut self, heading: &'static str) -> Self {
        self.group_heading = Some(heading);
        self
    }

    fn words(mut self, words: &'static str) -> Self {
        self.search_words = words;
        self
    }

    fn visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }

    fn searchable(mut self) -> Self {
        self.searchable_choices = true;
        self
    }

    fn edit_mode(mut self, mode: TextEditMode) -> Self {
        self.edit_mode = mode;
        self
    }

    fn binding(mut self, binding: Binding) -> Self {
        self.binding = binding;
        self
    }
}

pub struct SectionDef {
    pub id: &'static str,
    pub name: fn() -> &'static str,
    pub summary: fn() -> &'static str,
}

pub const SECTION_DEFS: [SectionDef; 7] = [
    SectionDef {
        id: "GAMEPLAY",
        name: || tr!("GAMEPLAY", "ゲームプレイ", "ИГРА"),
        summary: || {
            tr!(
                "speed, interface",
                "速度、インターフェース",
                "скорость, интерфейс"
            )
        },
    },
    SectionDef {
        id: "AUDIO",
        name: || tr!("AUDIO", "オーディオ", "ЗВУК"),
        summary: || tr!("volume, offset", "音量、オフセット", "громкость, смещение"),
    },
    SectionDef {
        id: "INPUT",
        name: || tr!("INPUT", "入力", "УПРАВЛЕНИЕ"),
        summary: || {
            tr!(
                "drum keys, hotkeys",
                "太鼓のキー、ショートカット",
                "клавиши, горячие клавиши"
            )
        },
    },
    SectionDef {
        id: "VIDEO",
        name: || tr!("VIDEO", "グラフィック", "ГРАФИКА"),
        summary: || {
            tr!(
                "display, frame rate",
                "画面、フレームレート",
                "экран, частота кадров"
            )
        },
    },
    SectionDef {
        id: "VIEW",
        name: || tr!("VIEW", "表示", "ВИД"),
        summary: || {
            tr!(
                "skin, colours, playfield",
                "スキン、色、プレイフィールド",
                "скин, цвета, поле"
            )
        },
    },
    SectionDef {
        id: "LIBRARY",
        name: || tr!("LIBRARY", "ライブラリ", "БИБЛИОТЕКА"),
        summary: || {
            tr!(
                "folders, song list",
                "フォルダ、曲リスト",
                "папки, список песен"
            )
        },
    },
    SectionDef {
        id: "SYSTEM",
        name: || tr!("SYSTEM", "システム", "СИСТЕМА"),
        summary: || tr!("language, online", "言語、オンライン", "язык, онлайн"),
    },
];

macro_rules! bool_binding {
    ($($field:ident).+) => {
        Binding::Bool {
            get: |c| c.$($field).+,
            set: |c, v| c.$($field).+ = v,
        }
    };
}

macro_rules! percent_binding {
    ($field:ident, $round:expr) => {
        Binding::Percent {
            get: |c| c.$field,
            set: |c, v| c.$field = v,
            round_step: $round,
        }
    };
}

macro_rules! enum_binding {
    ($ty:ty, $($field:ident).+) => {
        Binding::Enum {
            value: |c| c.$($field).+.name(),
            step: |c, dir| c.$($field).+ = c.$($field).+.step(dir),
            choices: |c| {
                let all = <$ty>::ALL;
                (
                    all.iter().map(|v| v.name().to_string()).collect(),
                    all.iter().position(|&v| v == c.$($field).+),
                )
            },
            pick: |c, i| {
                if let Some(&v) = <$ty>::ALL.get(i) {
                    c.$($field).+ = v;
                }
            },
        }
    };
}

#[cfg(test)]
pub fn item_id(item: Item) -> Cow<'static, str> {
    let base = describe(item).id;
    match item {
        Item::Key(i)
        | Item::PresetKey(i)
        | Item::Hotkey(i)
        | Item::Advanced(i)
        | Item::SkinPart(i) => Cow::Owned(format!("{base}_{i}")),
        _ => Cow::Borrowed(base),
    }
}

pub fn describe(item: Item) -> SettingDef {
    match item {
        Item::ScrollSpeed => SettingDef::new(
            "scroll_speed",
            Kind::Value,
            tr!("Scroll speed", "スクロール速度", "Скорость прокрутки"),
            tr!(
                "How fast notes travel. Shortcut: F3 / F4.",
                "ノーツが流れる速さ。ショートカット: F3 / F4。",
                "Как быстро летят ноты. Клавиши: F3 / F4."
            ),
        )
        .words("sv speed lane fast slow скорость нот быстро медленно"),

        Item::PlayfieldArea => SettingDef::new(
            "playfield_area",
            Kind::Action,
            tr!(
                "Playfield area",
                "プレイフィールドの範囲",
                "Область игрового поля"
            ),
            tr!(
                "Enter: edit where gameplay is drawn (drag, its edges, the wheel). In game: drag it about too.",
                "Enter: プレイを描く範囲を編集 (ドラッグ、端、ホイール)。プレイ中もドラッグで動かせます。",
                "Enter: где рисуется игра (тяните поле, его края, колесо). В игре его тоже можно тянуть."
            ),
        )
        .heading(tr!("Playfield", "プレイフィールド", "Игровое поле"))
        .words("size position resolution tablet размер позиция разрешение"),

        Item::InterfaceEditor => SettingDef::new(
            "interface_editor",
            Kind::Action,
            tr!(
                "Interface editor",
                "インターフェースエディター",
                "Редактор интерфейса"
            ),
            tr!(
                "Enter: move every part of the interface, add the UR and hit counters, and keep layouts as presets.",
                "Enter: インターフェースの各パーツを動かし、URと判定のカウンターを追加し、レイアウトをプリセットとして保存します。",
                "Enter: двигайте любую часть интерфейса, добавляйте счётчики UR и попаданий, храните раскладки в пресетах."
            ),
        )
        .words("hud ui layout skin editor move ur unstable rate counter 300 100 miss редактор счётчик"),

        Item::PlayfieldReset => SettingDef::new(
            "playfield_reset",
            Kind::Action,
            tr!(
                "Reset playfield area",
                "プレイフィールドを元に戻す",
                "Сбросить игровое поле"
            ),
            tr!(
                "Enter: make gameplay fill the whole screen again.",
                "Enter: プレイ画面を再び全画面にします。",
                "Enter: игра снова на весь экран."
            ),
        )
        .words("size position resolution tablet размер позиция разрешение"),

        Item::PlayfieldPreset => SettingDef::new(
            "playfield_preset",
            Kind::List,
            tr!(
                "Playfield preset",
                "プレイフィールドのプリセット",
                "Пресет игрового поля"
            ),
            tr!(
                "Enter: pick from a list (grouped by aspect ratio). Left/Right: previous/next.",
                "Enter: リストから選ぶ (縦横比ごと)。左/右: 前/次。",
                "Enter: выбрать из списка (по соотношению сторон). Влево/вправо: пред./след."
            ),
        )
        .words("size position resolution tablet размер позиция разрешение"),

        Item::Rate => SettingDef::new(
            "rate",
            Kind::Value,
            tr!("Speed (rate)", "再生速度 (レート)", "Скорость (рейт)"),
            tr!(
                "Song speed like DT (1.50x) / HT (0.75x). Song select: [ and ] (Shift = 0.25x steps).",
                "DT (1.50x) / HT (0.75x) のような曲の速さ。選曲画面: [ と ] (Shiftで0.25x刻み)。",
                "Скорость песни, как DT (1.50x) / HT (0.75x). В выборе песни: [ и ] (Shift = шаг 0.25x)."
            ),
        )
        .words("dt ht nightcore double half time ускорение замедление"),

        Item::RateKeepPitch => SettingDef::new(
            "rate_keep_pitch",
            Kind::Toggle,
            tr!(
                "Rate keeps pitch",
                "レートで音程を保つ",
                "Рейт сохраняет тон"
            ),
            tr!(
                "On: music sounds normal, just faster (DT). Off: pitch rises with speed (nightcore).",
                "オン: 音程はそのまま速くなる (DT)。オフ: 速さと共に音程も上がる (nightcore)。",
                "Вкл: музыка просто быстрее (DT). Выкл: тон растёт со скоростью (nightcore)."
            ),
        )
        .words("nightcore daycore тон высота")
        .binding(bool_binding!(rate_keep_pitch)),

        Item::Offset => SettingDef::new(
            "offset",
            Kind::Value,
            tr!("Global offset", "全体のオフセット", "Общее смещение"),
            tr!(
                "For every map. Positive brings the notes earlier, so lower it if you hit late. In a song, - / + set that map's own offset on top. Where 0 is depends on the offset scale below.",
                "全譜面に共通。プラスでノーツが早くなるので、叩くのが遅れるなら下げます。曲中の - / + でその譜面だけのオフセットを足せます。0の位置は下のオフセットの基準で決まります。",
                "Для всех карт. Плюс сдвигает ноты раньше, так что уменьшите, если бьёте поздно. В песне - / + (и O) задают смещение этой карты сверху. Где ноль, зависит от шкалы смещения ниже."
            ),
        )
        .heading(tr!("Offset", "オフセット", "Смещение"))
        .words("latency delay sync timing universal osu late early задержка рассинхрон тайминг опаздывает раньше позже"),

        Item::OffsetScale => SettingDef::new(
            "offset_scale",
            Kind::List,
            tr!("Offset scale", "オフセットの基準", "Шкала смещения"),
            tr!(
                "osu!: follows the audio position being mixed. By sound: follows the estimated position you hear. Positive values bring notes earlier on both scales. Switching preserves your current timing.",
                "osu!: ミキサーが処理中の音声位置が基準。音基準: 聞こえている音声の推定位置が基準。どちらもプラスでノーツが早くなります。切り替えても現在のタイミングは変わりません。",
                "osu!: отсчёт от позиции аудио в микшере. По звуку: отсчёт от позиции, которую вы слышите с учётом задержки вывода. На обеих шкалах плюс сдвигает ноты раньше. Переключение сохраняет текущий тайминг."
            ),
        )
        .words("latency delay sync timing universal osu late early задержка рассинхрон тайминг опаздывает раньше позже"),

        Item::VisualOffset => SettingDef::new(
            "visual_offset",
            Kind::Value,
            tr!("Visual offset", "表示オフセット", "Смещение картинки"),
            tr!(
                "Draws notes earlier to make up for display lag; raise it if notes reach the drum after the beat. Judging stays on the audio. In a song: Ctrl + - / +.",
                "画面の遅れを補うためノーツを早めに描きます。拍より遅れて届くなら上げます。判定は音のまま。曲中: Ctrl + - / +。",
                "Рисует ноты раньше, чтобы скрыть задержку экрана; увеличьте, если ноты опаздывают. Судит по звуку. В песне: Ctrl + - / +."
            ),
        )
        .words("latency delay sync timing universal osu late early задержка рассинхрон тайминг опаздывает раньше позже"),

        Item::Calibrate => SettingDef::new(
            "calibrate",
            Kind::Action,
            tr!(
                "Offset calibration",
                "オフセット調整",
                "Калибровка смещения"
            ),
            tr!(
                "Enter: measure your offset by ear, then check and fine-tune it on the playfield.",
                "Enter: 耳で合わせてオフセットを測定し、プレイ画面で確認して微調整します。",
                "Enter: замерьте смещение на слух, затем проверьте и подстройте его на дорожке."
            ),
        )
        .words("latency delay sync timing universal osu late early задержка рассинхрон тайминг опаздывает раньше позже"),

        Item::CalibrationBpm => SettingDef::new(
            "calibration_bpm",
            Kind::Value,
            tr!("Calibration tempo", "調整のテンポ", "Темп калибровки"),
            tr!(
                "Tempo of the calibration click track. Pick one close to the maps you play.",
                "調整用クリック音のテンポ。よく遊ぶ譜面に近いものを選んでください。",
                "Темп метронома для калибровки. Выберите близкий к вашим картам."
            ),
        ),

        Item::LiveOffset => SettingDef::new(
            "live_offset",
            Kind::Toggle,
            tr!(
                "Live offset suggestion",
                "プレイ中のオフセット提案",
                "Подсказка смещения в игре"
            ),
            tr!(
                "While playing, suggest an offset from your recent hits. To apply it with a key, give \"Song: apply offset suggestion\" one in the hotkeys.",
                "プレイ中、最近の叩きからオフセットを提案します。キーで適用するには、ホットキーで「曲: オフセットの提案を適用」に割り当ててください。",
                "Во время игры подсказывает смещение по последним ударам. Чтобы применять клавишей, назначьте \"Песня: применить подсказку смещения\" в хоткеях."
            ),
        )
        .words("latency timing задержка тайминг")
        .binding(bool_binding!(show_offset_hint)),

        Item::LiveOffsetUr => SettingDef::new(
            "live_offset_ur",
            Kind::Toggle,
            tr!(
                "Scale suggestion to UR",
                "提案をURに合わせる",
                "Подсказка с учётом UR"
            ),
            tr!(
                "On: more hits and a +- margin when your UR is high. Off: plain average of the last 40 hits.",
                "オン: URが高いと多めの叩きと±の幅を使う。オフ: 直近40回の単純な平均。",
                "Вкл: при высоком UR больше ударов и запас +-. Выкл: среднее последних 40 ударов."
            ),
        )
        .words("latency timing задержка тайминг")
        .binding(bool_binding!(offset_hint_ur_scaled)),

        Item::VsyncCompensation => SettingDef::new(
            "vsync_compensation",
            Kind::Toggle,
            tr!("Vsync compensation", "垂直同期の補正", "Компенсация vsync"),
            tr!(
                "With vsync, notes are drawn where they'll be once the frame is on screen, as with unlimited fps.",
                "垂直同期でも、FPS無制限と同じくフレームが映る時の位置にノーツを描きます。",
                "С vsync ноты рисуются там, где будут, когда кадр покажется, как без ограничения FPS."
            ),
        )
        .heading(tr!("Vsync", "垂直同期", "Vsync"))
        .words("latency lag input delay задержка лаг"),

        Item::VsyncTune => SettingDef::new(
            "vsync_tune",
            Kind::Value,
            tr!(
                "Vsync compensation: fine tune",
                "垂直同期の補正: 微調整",
                "Компенсация vsync: точно"
            ),
            tr!(
                "Added to the vsync compensation: raise it if you hit late by sight with vsync. Vsync calibration finds it.",
                "垂直同期の補正に足す値。垂直同期で見て叩くと遅れるなら上げます。垂直同期の調整で求まります。",
                "Добавка к компенсации vsync: увеличьте, если с vsync бьёте поздно на глаз. Её находит калибровка vsync."
            ),
        )
        .words("latency lag input delay задержка лаг"),

        Item::VsyncCalibrate => SettingDef::new(
            "vsync_calibrate",
            Kind::Action,
            tr!("Vsync calibration", "垂直同期の調整", "Калибровка vsync"),
            tr!(
                "Enter: hit notes by sight, sound off, in vsync; it sets the fine tune. Calibrate the offset first.",
                "Enter: 音なし・垂直同期で見て叩き、微調整を設定します。先にオフセットを調整してください。",
                "Enter: бейте ноты на глаз без звука с vsync; выставит точную настройку. Сначала смещение."
            ),
        )
        .words("latency lag input delay задержка лаг"),

        Item::ResumeDelay => SettingDef::new(
            "resume_delay",
            Kind::Value,
            tr!("Resume delay", "再開までの待ち時間", "Задержка продолжения"),
            tr!(
                "Countdown before the song continues after the pause menu (0 = at once).",
                "ポーズメニューの後、曲が再開するまでのカウントダウン (0 = すぐ)。",
                "Отсчёт перед продолжением после паузы (0 = сразу)."
            ),
        ),

        Item::Interface => SettingDef::new(
            "interface",
            Kind::Toggle,
            tr!("Interface", "インターフェース", "Интерфейс"),
            tr!(
                "Score, accuracy, bars and more during play. Its key (Shift+Tab unless changed below) toggles it in a song.",
                "プレイ中のスコア、精度、バーなど。そのキー (変更しなければShift+Tab) で曲中に切り替えます。",
                "Счёт, точность, полосы и прочее в игре. Его клавиша (Shift+Tab, если не изменить) переключает в песне."
            ),
        )
        .heading(tr!("Interface", "インターフェース", "Интерфейс"))
        .words("hud ui hide скрыть худ"),

        Item::InterfaceHides => SettingDef::new(
            "interface_hides",
            Kind::List,
            tr!(
                "Interface toggle hides",
                "切り替えで隠すもの",
                "Что скрывает переключение"
            ),
            tr!(
                "What hiding the interface hides. Enter opens the list; Enter or a click ticks a part on or off.",
                "インターフェースを隠す時に隠すもの。Enterでリスト。Enterかクリックで項目をオン/オフ。",
                "Что прячется вместе с интерфейсом. Enter открывает список; Enter или клик отмечает часть."
            ),
        )
        .words("hud ui hide скрыть худ"),

        Item::SongSelectLayout => SettingDef::new(
            "song_select_layout",
            Kind::Action,
            tr!(
                "Song select layout",
                "選曲画面のレイアウト",
                "Макет выбора песни"
            ),
            tr!(
                "Drag the edge between the song list and the map panel. Enter: back to the default.",
                "曲リストと譜面パネルの間の境目をドラッグ。Enter: 初期設定に戻す。",
                "Тяните границу между списком песен и панелью карты. Enter: по умолчанию."
            ),
        ),

        Item::InterfaceKey => SettingDef::new(
            "interface_key",
            Kind::Key,
            tr!(
                "Interface toggle key",
                "インターフェースの切替キー",
                "Клавиша интерфейса"
            ),
            tr!(
                "Enter, then press a key or modifier combination to show / hide the interface in a song. Delete: none.",
                "Enterを押してから、曲中にインターフェースを出し入れするキー (Ctrl / Alt / Shift / Superも可) を押す。Delete: なし。",
                "Enter, затем клавиша (Ctrl / Alt / Shift / Super тоже можно), что прячет / показывает интерфейс в песне. Delete: нет."
            ),
        )
        .words("hud ui hide скрыть худ"),

        Item::AutoplayStyle => SettingDef::new(
            "autoplay_style",
            Kind::List,
            tr!(
                "Autoplay playstyle",
                "オートプレイの叩き方",
                "Стиль автоигры"
            ),
            tr!(
                "Which hand autoplay hits each note with: kddk full / semi alternate, single tap, roll, or ddkk.",
                "オートプレイが各ノーツをどちらの手で叩くか: kddkのフル/セミ交互、片手、ロール、ddkk。",
                "Какой рукой автоигра бьёт каждую ноту: kddk полное / частичное чередование, одной рукой, ролл или ddkk."
            ),
        )
        .heading(tr!("Autoplay", "オートプレイ", "Автоигра"))
        .words("auto bot кдд авто бот")
        .binding(enum_binding!(autoplay::Style, autoplay.style)),

        Item::AutoplayBinding => SettingDef::new(
            "autoplay_binding",
            Kind::List,
            tr!(
                "Autoplay binding",
                "オートプレイのキー配置",
                "Раскладка автоигры"
            ),
            tr!(
                "The order autoplay's four keys light the drum in (kddk): 1324 puts each hand's don on the other side.",
                "オートプレイの4つのキーが太鼓を光らせる順番 (kddk): 1324は各手のドンを反対側にします。",
                "Порядок, в котором четыре клавиши автоигры зажигают барабан (kddk): 1324 ставит дон каждой руки на другую сторону."
            ),
        )
        .words("auto bot кдд авто бот"),

        Item::AutoplayLeftHanded => SettingDef::new(
            "autoplay_left_handed",
            Kind::Toggle,
            tr!(
                "Autoplay left-handed",
                "オートプレイを左利きに",
                "Автоигра левой рукой"
            ),
            tr!(
                "Autoplay leads with the left hand instead of the right.",
                "オートプレイが右手ではなく左手から叩きます。",
                "Автоигра начинает с левой руки, а не с правой."
            ),
        )
        .words("auto bot кдд авто бот")
        .binding(bool_binding!(autoplay.left_handed)),

        Item::SkinParts => SettingDef::new(
            "skin_parts",
            Kind::List,
            tr!("Skin parts", "スキンのパーツ", "Части скина"),
            tr!(
                "What's drawn from a skin, and which: the skin above, built-in, or any other (mix them). Enter opens the list.",
                "スキンから描くものとその出どころ: 上のスキン、内蔵、または他のどれか (混ぜられます)。Enterでリスト。",
                "Что берётся из скина и из какого: скин выше, встроенный или любой другой (можно смешивать). Enter: список."
            ),
        )
        .words("theme notes look тема внешний вид ноты"),

        Item::SkinPart(i) => SettingDef::new(
            "skin_part",
            Kind::List,
            crate::skin::Part::ALL.get(i).map_or(
                tr!("Skin part", "スキンのパーツ", "Часть скина"),
                |p| p.label(),
            ),
            tr!(
                "What's drawn from a skin, and which: the skin above, built-in, or any other (mix them). Enter opens the list.",
                "スキンから描くものとその出どころ: 上のスキン、内蔵、または他のどれか (混ぜられます)。Enterでリスト。",
                "Что берётся из скина и из какого: скин выше, встроенный или любой другой (можно смешивать). Enter: список."
            ),
        )
        .searchable(),

        Item::Key(i) => {
            let def = SettingDef::new(
                "key",
                Kind::Key,
                key_label(i),
                tr!(
                    "Enter, then press the new key, or a button of a gamepad or drum controller (Delete: none, Esc: cancel). Backspace: back to the default.",
                    "Enterを押してから新しいキー、またはゲームパッドや太鼓コントローラーのボタンを押す (Delete: なし、Esc: 取消)。Backspace: 初期設定に戻す。",
                    "Enter, затем новая клавиша или кнопка геймпада или барабана (Delete: нет, Esc: отмена). Backspace: по умолчанию."
                ),
            )
            .words("keybind binding shortcut hotkey бинд клавиша кнопка");
            if i == 0 {
                def.heading(tr!("Drum", "太鼓", "Барабан"))
            } else {
                def
            }
        }

        Item::PresetKey(i) => {
            let label = if i == 0 {
                tr!(
                    "Previous preset key",
                    "前のプリセットのキー",
                    "Клавиша: пред. пресет"
                )
            } else {
                tr!(
                    "Next preset key",
                    "次のプリセットのキー",
                    "Клавиша: след. пресет"
                )
            };
            let def = SettingDef::new(
                "preset_key",
                Kind::Key,
                label,
                tr!(
                    "Steps through playfield presets anywhere (also in game). Enter, then press a key or modifier combination. Delete: none.",
                    "どこでも (プレイ中も) プレイフィールドのプリセットを切り替えます。Enterの後にキーか修飾キーの組み合わせ。Delete: なし。",
                    "Листает пресеты поля везде (и в игре). Enter, затем клавиша или комбинация с модификаторами. Delete: нет."
                ),
            )
            .words("keybind binding shortcut hotkey бинд клавиша кнопка");
            if i == 0 {
                def.heading(tr!(
                    "Playfield presets",
                    "プレイフィールドのプリセット",
                    "Пресеты поля"
                ))
            } else {
                def
            }
        }

        Item::Hotkey(i) => {
            let mut def = SettingDef::new(
                "hotkey",
                Kind::Key,
                crate::keys::Hotkey::ALL[i].label(),
                tr!(
                    "Enter, then press the new key, Ctrl / Alt / Shift / Super (Cmd) too (Delete: none, Esc: cancel). Backspace: the default.",
                    "Enterの後に新しいキー (Ctrl / Alt / Shift / Super (Cmd)も可)。Delete: なし、Esc: 取消。Backspace: 初期設定。",
                    "Enter, затем новая клавиша, можно с Ctrl / Alt / Shift / Super (Cmd) (Delete: нет, Esc: отмена). Backspace: исходная."
                ),
            )
            .words("keybind binding shortcut hotkey бинд клавиша кнопка");
            match i {
                0 => def = def.heading(tr!("In a song", "プレイ中", "В песне")),
                6 => def = def.heading(tr!("Song select", "選曲画面", "Выбор песни")),
                18 => def = def.heading(tr!("Results", "リザルト", "Результаты")),
                21 => def = def.heading(tr!("Anywhere", "どこでも", "Везде")),
                _ => {}
            }
            def
        }

        Item::TouchLayout => SettingDef::new(
            "touch_layout",
            Kind::List,
            tr!("Touch layout", "タッチの配置", "Сенсорная раскладка"),
            tr!(
                "Touch screens: the screen is four columns, left to right (K = rim / kat, D = centre / don).",
                "タッチ画面: 画面を左から4列に分けます (K = ふち / カッ、D = 面 / ドン)。",
                "Сенсорный экран: четыре столбца слева направо (K = край / кат, D = центр / дон)."
            ),
        )
        .words("phone android tablet телефон андроид планшет")
        .binding(enum_binding!(config::TouchLayout, touch_layout)),

        Item::Screenshots => SettingDef::new(
            "screenshots",
            Kind::List,
            tr!("Screenshots", "スクリーンショット", "Скриншоты"),
            tr!(
                "Where a screenshot goes: on the clipboard to paste, as a picture in the Screenshots folder, or both.",
                "スクリーンショットの行き先: 貼り付け用のクリップボード、Screenshotsフォルダの画像、またはその両方。",
                "Куда идёт скриншот: в буфер обмена, картинкой в папку Screenshots или туда и туда."
            ),
        )
        .words("picture clipboard screen картинка буфер экран")
        .binding(enum_binding!(config::ScreenshotTo, screenshot_to)),

        Item::Language => SettingDef::new(
            "language",
            Kind::List,
            tr!("Language", "言語 (Language)", "Язык (Language)"),
            tr!(
                "The language of menus, settings and messages. Song titles stay as their maps have them.",
                "メニュー、設定、メッセージの言語。曲名は譜面のままです。",
                "Язык меню, настроек и сообщений. Названия песен остаются как в картах."
            ),
        )
        .words("english japanese russian locale английский японский русский")
        .binding(enum_binding!(lang::Lang, language)),

        Item::UiFont => SettingDef::new(
            "ui_font",
            Kind::List,
            tr!("Interface font", "表示フォント", "Шрифт интерфейса"),
            tr!(
                "Choose an installed font, or the built-in pixel font. Missing characters use the built-in font.",
                "インストール済みフォントか内蔵ピクセルフォントを選択。足りない文字は内蔵フォントで表示します。",
                "Выберите установленный шрифт или встроенный пиксельный. Недостающие символы рисуются встроенным шрифтом."
            ),
        )
        .words("font typeface system custom pixel шрифт системный свой пиксельный フォント")
        .searchable(),

        Item::ShowPlayfieldSize => SettingDef::new(
            "show_playfield_size",
            Kind::Toggle,
            tr!(
                "Show playfield size",
                "プレイフィールドのサイズを表示",
                "Показывать размер поля"
            ),
            tr!(
                "Show the playfield's resolution in the bottom-right corner during play.",
                "プレイ中、右下にプレイフィールドの解像度を表示します。",
                "Показывать разрешение поля в правом нижнем углу во время игры."
            ),
        )
        .words("size position resolution tablet размер позиция разрешение")
        .binding(bool_binding!(show_playfield_size)),

        Item::WheelResize => SettingDef::new(
            "wheel_resize",
            Kind::Toggle,
            tr!(
                "Wheel resizes playfield",
                "ホイールでサイズを変える",
                "Колесо меняет размер поля"
            ),
            tr!(
                "During play, the mouse wheel makes the playfield bigger or smaller (it always does in its editor).",
                "プレイ中、マウスホイールでプレイフィールドを拡大・縮小します (エディタでは常に)。",
                "В игре колесо мыши увеличивает или уменьшает поле (в его редакторе всегда)."
            ),
        )
        .words("size position resolution tablet размер позиция разрешение")
        .binding(bool_binding!(wheel_resizes_playfield)),

        Item::KiaiEffects => SettingDef::new(
            "kiai_effects",
            Kind::Toggle,
            tr!("Kiai effects", "キアイの演出", "Эффекты киай"),
            tr!(
                "During kiai time, tint the lane and pulse the hit target with the beat. The main menu joins in too.",
                "キアイタイム中、レーンに色を付け、判定枠を拍に合わせて脈打たせます。メインメニューも盛り上がります。",
                "В киай подкрашивать дорожку и пульсировать мишень в такт. Главное меню тоже оживает."
            ),
        )
        .heading(tr!("Effects", "エフェクト", "Эффекты"))
        .words("effects flash эффекты вспышки")
        .binding(bool_binding!(kiai_effects)),

        Item::PreviewDrum => SettingDef::new(
            "preview_drum",
            Kind::Toggle,
            tr!(
                "Drum in the preview",
                "プレビューの太鼓",
                "Барабан в превью"
            ),
            tr!(
                "Song select's preview shows the drum at the start of its lane. Off: just the lane.",
                "曲選択のプレビューでレーンの左端に太鼓を表示します。オフ: レーンだけ。",
                "Превью в выборе песни показывает барабан в начале дорожки. Выкл.: только дорожка."
            ),
        )
        .words("drum preview song select барабан превью выбор песни")
        .binding(bool_binding!(preview_drum)),

        Item::MenuGlitch => SettingDef::new(
            "menu_glitch",
            Kind::Toggle,
            tr!("Menu glitch", "メニューのグリッチ", "Глитч в меню"),
            tr!(
                "Notes on the main menu glitch when hit, and the whole screen with them and between menus. Off: they still spin and jump.",
                "メインメニューのノーツが叩くとグリッチし、画面全体もそのときとメニューの切り替えでグリッチします。オフでも回って跳ねます。",
                "Ноты в главном меню глитчат от удара, а весь экран вместе с ними и при переходе между меню. Выкл.: они всё равно крутятся и подпрыгивают."
            ),
        )
        .words("animation spin transition effects анимация эффекты переход")
        .binding(bool_binding!(menu_glitch)),

        Item::BlackLane => SettingDef::new(
            "black_lane",
            Kind::Toggle,
            tr!("Black lane", "黒いレーン", "Чёрная дорожка"),
            tr!(
                "The lane the notes scroll on, and the drum's panel, are pure black: no kiai tint, no skin's lane picture.",
                "ノーツが流れるレーンと太鼓のパネルを真っ黒に。キアイの色もスキンのレーン画像もなし。",
                "Дорожка, по которой едут ноты, и панель барабана полностью чёрные: без подсветки киай и картинки дорожки из скина."
            ),
        )
        .words("dark playfield background contrast тёмный фон поле контраст")
        .binding(bool_binding!(black_lane)),

        Item::TrueNotes => SettingDef::new(
            "true_notes",
            Kind::Toggle,
            tr!(
                "Show true notes",
                "本当のノーツを表示",
                "Показывать настоящие ноты"
            ),
            tr!(
                "Some .tko maps draw notes as another colour or size until just before the hit. On: every note shows what it is.",
                "一部の.tko譜面は叩く直前までノーツを別の色や大きさで描きます。オン: すべてのノーツが本当の姿で表示されます。",
                "Некоторые .tko-карты рисуют ноты другим цветом или размером почти до самого удара. Вкл.: каждая нота видна такой, какая она есть."
            ),
        )
        .words("tko lie fake colour color size honest truth gimmick настоящие цвет размер обман гиммик")
        .binding(bool_binding!(true_notes)),

        Item::CalmMaps => SettingDef::new(
            "calm_maps",
            Kind::Toggle,
            tr!(
                "Reduce map effects",
                "譜面の演出を控えめに",
                "Ослабить эффекты карт"
            ),
            tr!(
                ".tko maps flash, glitch and tear the screen a quarter as hard, and turn, zoom and move the playfield half as far. Notes are hit at the same moments.",
                ".tko譜面のフラッシュ、グリッチ、画面の乱れを4分の1に、プレイフィールドの回転、ズーム、移動を半分にします。ノーツを叩くタイミングは変わりません。",
                ".tko-карты вспыхивают, глитчат и рвут экран вчетверо слабее, а поворачивают, приближают и двигают поле вдвое меньше. Ноты бьются в те же моменты."
            ),
        )
        .words("tko reduce calm flash glitch shake epilepsy photosensitive motion effects ослабить эффекты вспышки эпилепсия")
        .binding(bool_binding!(calm_maps)),

        Item::DrumMenus => SettingDef::new(
            "drum_menus",
            Kind::Toggle,
            tr!(
                "Drum keys in menus",
                "メニューで太鼓のキーを使う",
                "Клавиши барабана в меню"
            ),
            tr!(
                "Song select, its mods and the pause menu follow the drum: the rims go up and down, either face picks. In song select Tab moves between the song list and the rows of buttons above and below it, and your drum keys don't type unless the search box is picked.",
                "選曲、Mod選択、ポーズメニューを太鼓で操作します。フチで上下、面で決定。選曲ではTabで曲リストと上下のボタン列を移動します。検索欄を選んでいない間、太鼓のキーは文字を入力しません。",
                "Выбор песни, его моды и меню паузы слушаются барабана: края двигают вверх и вниз, центр выбирает. В выборе песни Tab переключает между списком и рядами кнопок сверху и снизу, а клавиши барабана не печатают, пока не выбрано поле поиска."
            ),
        )
        .words("navigate controller keys tab song select menu барабан меню навигация"),

        Item::AltF4LeavesMap => SettingDef::new(
            "alt_f4_leaves_map",
            Kind::Toggle,
            tr!(
                "Alt+F4 leaves the map",
                "Alt+F4で譜面を抜ける",
                "Alt+F4 выходит из карты"
            ),
            tr!(
                "Like osu!stable: Alt+F4 while playing or watching a replay quits the map back to song select instead of closing the game. Anywhere else it closes the game as usual.",
                "osu!stableと同じ: プレイ中やリプレイ観戦中のAlt+F4で、ゲームを閉じず選曲に戻ります。それ以外の画面では今まで通りゲームを閉じます。",
                "Как в osu!stable: Alt+F4 во время игры или повтора выходит из карты в выбор песни, а не закрывает игру. В остальных местах игра закрывается как обычно."
            ),
        )
        .words("quit exit close stable leave escape выход закрыть выйти")
        .binding(bool_binding!(alt_f4_leaves_map)),

        Item::HideGreat => SettingDef::new(
            "hide_great",
            Kind::Toggle,
            tr!(
                "Hide GREAT splash",
                "GREATの表示を隠す",
                "Скрыть вспышку GREAT"
            ),
            tr!(
                "No flash and no \"GREAT\" on 300s, like skins with an empty hit300: only OKs and misses show.",
                "300で光らず\"GREAT\"も出しません (空のhit300のスキンと同じ)。OKとミスだけが出ます。",
                "Без вспышки и \"GREAT\" на 300, как у скинов с пустым hit300: видны только OK и промахи."
            ),
        )
        .words("effects flash эффекты вспышки")
        .binding(bool_binding!(hide_great)),

        Item::FailRestart => SettingDef::new(
            "fail_restart",
            Kind::Toggle,
            tr!(
                "Restart on SD/PF fail",
                "SD/PF失敗で即リトライ",
                "Рестарт при провале SD/PF"
            ),
            tr!(
                "When Sudden Death or Perfect fails a play, the map starts over straight away instead of going to the results.",
                "Sudden DeathやPerfectで失敗したとき、リザルトに行かずすぐに最初からやり直します。",
                "Когда Sudden Death или Perfect заваливают игру, карта сразу начинается заново, без экрана результатов."
            ),
        )
        .heading(tr!("Pause and retry", "ポーズとリトライ", "Пауза и повтор"))
        .words("auto restart retry sudden death perfect fail sd pf авто рестарт перезапуск провал")
        .binding(bool_binding!(fail_restart)),

        Item::InstantRestart => SettingDef::new(
            "instant_restart",
            Kind::Toggle,
            tr!("Instant restart", "即時リトライ", "Мгновенный рестарт"),
            tr!(
                "On: restart immediately. Off: hold restart for two seconds while the screen darkens. Release to cancel and fade back in.",
                "オン: 即座にリトライ。オフ: リトライを2秒間押し続けると暗転してリトライ。離すとキャンセルして明るさが戻ります。",
                "Вкл: повтор сразу. Выкл: удерживайте рестарт две секунды до полного затемнения. Отпустите, чтобы отменить рестарт и плавно убрать затемнение."
            ),
        )
        .binding(bool_binding!(instant_restart)),

        Item::ChatFilter => SettingDef::new(
            "chat_filter",
            Kind::Toggle,
            tr!("Chat filter", "チャットフィルター", "Фильтр чата"),
            tr!(
                "Stars out swear words in friends' messages, the global chat and lobby chats.",
                "フレンドのメッセージ、全体チャット、ロビーのチャットの悪口を伏せ字にします。",
                "Заменяет мат звёздочками в сообщениях друзей, общем чате и чатах лобби."
            ),
        )
        .heading(tr!("Online", "オンライン", "Онлайн"))
        .words("swear profanity мат цензура"),

        Item::MessageSound => SettingDef::new(
            "message_sound",
            Kind::Toggle,
            tr!("Message sound", "メッセージの音", "Звук сообщений"),
            tr!(
                "A soft chime when a friend messages you (not while you're playing).",
                "フレンドからメッセージが届くと小さく鳴ります (プレイ中は鳴りません)。",
                "Тихий звон, когда друг пишет вам (не во время игры)."
            ),
        )
        .words("ping chat звук пинг")
        .binding(bool_binding!(message_sound)),

        Item::LobbyAlerts => SettingDef::new(
            "lobby_alerts",
            Kind::Toggle,
            tr!("Lobby alerts", "ロビーの通知", "Уведомления лобби"),
            tr!(
                "In a multiplayer lobby, a sound (and the taskbar flashing while the game is in the background) when everyone's ready, when everyone waits only for you, and when the match starts.",
                "マルチのロビーで、全員の準備ができた時、あなただけを待っている時、試合が始まる時に音で知らせます (ゲームが裏にある時はタスクバーも点滅)。",
                "В лобби мультиплеера звук (а если игра свёрнута — ещё и мигание на панели задач), когда все готовы, когда ждут только вас и когда начинается матч."
            ),
        )
        .words("multiplayer ready notification sound flash taskbar мультиплеер готов уведомление звук")
        .binding(bool_binding!(lobby_alerts)),

        Item::NotifyPlaying => SettingDef::new(
            "notify_playing",
            Kind::Toggle,
            tr!(
                "Notify: friend playing",
                "通知: フレンドのプレイ",
                "Уведомлять: друг играет"
            ),
            tr!(
                "A pop-up each time a friend starts a map (click it to watch).",
                "フレンドが譜面を始めるたびにポップアップ (クリックで観戦)。",
                "Всплывашка, когда друг начинает карту (клик — смотреть)."
            ),
        )
        .words("notification ping friends оповещения пинг друзья")
        .binding(bool_binding!(notify_playing)),

        Item::NotifyOnline => SettingDef::new(
            "notify_online",
            Kind::Toggle,
            tr!(
                "Notify: friend online",
                "通知: フレンドのログイン",
                "Уведомлять: друг в сети"
            ),
            tr!(
                "A pop-up when a friend comes online.",
                "フレンドがログインするとポップアップ。",
                "Всплывашка, когда друг заходит в сеть."
            ),
        )
        .words("notification ping friends оповещения пинг друзья")
        .binding(bool_binding!(notify_online)),

        Item::NotifyMessages => SettingDef::new(
            "notify_messages",
            Kind::Toggle,
            tr!(
                "Notify: messages",
                "通知: メッセージ",
                "Уведомлять: сообщения"
            ),
            tr!(
                "A pop-up when a friend messages you (they still count as unread when off).",
                "フレンドからメッセージが届くとポップアップ (オフでも未読として数えます)。",
                "Всплывашка, когда друг пишет вам (выключено — всё равно считаются непрочитанными)."
            ),
        )
        .heading(tr!("Notifications", "通知", "Уведомления"))
        .words("notification ping friends оповещения пинг друзья")
        .binding(bool_binding!(notify_messages)),

        Item::NotifyMentions => SettingDef::new(
            "notify_mentions",
            Kind::Toggle,
            tr!(
                "Notify: chat mentions",
                "通知: チャットでの呼びかけ",
                "Уведомлять: упоминания"
            ),
            tr!(
                "A pop-up when someone says your name in the global chat.",
                "全体チャットで誰かがあなたの名前を出すとポップアップ。",
                "Всплывашка, когда кто-то называет вас в общем чате."
            ),
        )
        .words("notification ping friends оповещения пинг друзья")
        .binding(bool_binding!(notify_mentions)),

        Item::NotifyRequests => SettingDef::new(
            "notify_requests",
            Kind::Toggle,
            tr!(
                "Notify: friend requests",
                "通知: フレンド申請",
                "Уведомлять: заявки в друзья"
            ),
            tr!(
                "A pop-up when someone sends you a friend request.",
                "フレンド申請が届くとポップアップ。",
                "Всплывашка, когда вам присылают заявку в друзья."
            ),
        )
        .words("notification ping friends оповещения пинг друзья")
        .binding(bool_binding!(notify_requests)),

        Item::ShowConverts => SettingDef::new(
            "show_converts",
            Kind::Toggle,
            tr!(
                "Show osu!standard converts",
                "osu!standardの変換譜面を表示",
                "Карты osu!standard (конверты)"
            ),
            tr!(
                "Also list standard maps, converted to taiko like osu! does.",
                "standardの譜面も、osu!と同じく太鼓に変換して並べます。",
                "Показывать и карты standard, переделанные в taiko, как в osu!."
            ),
        )
        .heading(tr!("Song select", "選曲画面", "Выбор песни"))
        .words("library beatmaps maps osu stable библиотека карты песни"),

        Item::SongHeadings => SettingDef::new(
            "song_headings",
            Kind::Toggle,
            tr!(
                "Song list headings",
                "曲リストの見出し",
                "Заголовки в списке песен"
            ),
            tr!(
                "Group songs under headings you open and close (stars, letters, BPM...). Off: one list in the sort's order; by difficulty, each difficulty on its own.",
                "曲を開閉できる見出し (星、頭文字、BPMなど) ごとにまとめます。オフ: 並び順のまま一つのリストに。難易度順では難易度ごとに並べます。",
                "Группировать песни под заголовками, которые открываются и закрываются (звёзды, буквы, BPM...). Выкл.: один список по сортировке; по сложности — каждая сложность отдельно."
            ),
        )
        .words("song select list groups sort tabs flat difficulty список группы сортировка вкладки сложность"),

        Item::SongsFolder => SettingDef::new(
            "songs_folder",
            Kind::List,
            tr!("Songs folder", "Songsフォルダ", "Папка Songs"),
            tr!(
                "The folder your maps are in. Enter: browse, type a path, or go back to finding osu!'s.",
                "譜面のあるフォルダ。Enter: 参照、パスを入力、またはosu!のものを探すに戻す。",
                "Папка с вашими картами. Enter: обзор, ввести путь или снова искать папку osu!."
            ),
        )
        .words("library beatmaps maps osu stable библиотека карты песни")
        .edit_mode(TextEditMode::FolderPath),

        Item::JourneySaveTo => SettingDef::new(
            "journey_save_to",
            Kind::List,
            tr!(
                "Journey save folder",
                "ジャーニーの保存先",
                "Папка сохранения Journey"
            ),
            tr!(
                "Where maps saved from Journey go: taiko.rs's own folder (default) or osu!'s Songs folder.",
                "ジャーニーで保存した譜面の保存先: taiko.rsフォルダ（標準）またはosu!のSongsフォルダ。",
                "Куда сохранять карты из Journey: папка taiko.rs (по умолчанию) или папка osu! Songs."
            ),
        )
        .heading(tr!("Journey", "ジャーニー", "Journey"))
        .words("library beatmaps maps osu stable библиотека карты песни")
        .binding(enum_binding!(config::JourneySaveTo, journey_save_to)),

        Item::JourneySaveOnLike => SettingDef::new(
            "journey_save_on_like",
            Kind::Toggle,
            tr!(
                "Save Journey map on like",
                "いいね時に譜面を保存",
                "Сохранять карту Journey при лайке"
            ),
            tr!(
                "Automatically move a cached Journey map into your library when you like it.",
                "ジャーニーでいいねした譜面を自動でライブラリに保存します。",
                "Автоматически переносить карту из кэша Journey в библиотеку при лайке."
            ),
        )
        .words("library beatmaps maps osu stable библиотека карты песни")
        .binding(bool_binding!(journey_save_on_like)),

        Item::TjaFolder => SettingDef::new(
            "tja_folder",
            Kind::List,
            tr!("TJA charts folder", "TJA譜面フォルダ", "Папка TJA-чартов"),
            tr!(
                "Where your .tja charts are read from (and dropped ones are copied to). They play here only: no online scores yet. Enter: browse, type a path, or go back to Tja beside the taiko.rs maps.",
                ".tja譜面を読み込むフォルダ (ドロップした譜面のコピー先)。このPCでのみ遊べます: オンラインスコアはまだありません。Enter: 参照、パスを入力、またはtaiko.rs譜面の隣のTjaに戻す。",
                "Откуда читаются чарты .tja (и куда копируются брошенные в окно). Играются только здесь: онлайн-рекордов пока нет. Enter: обзор, ввести путь или вернуть Tja рядом с картами taiko.rs."
            ),
        )
        .words("tja taiko jiro opentaiko charts folder чарты папка")
        .edit_mode(TextEditMode::FolderPath),

        Item::DataFolder => SettingDef::new(
            "data_folder",
            Kind::List,
            tr!(
                "Game data folder",
                "ゲームデータのフォルダ",
                "Папка данных игры"
            ),
            tr!(
                "Replays, scores, videos, downloaded maps, skins and caches. Enter: move them to another folder or drive.",
                "リプレイ、スコア、動画、ダウンロードした譜面、スキン、キャッシュ。Enter: 別のフォルダやドライブへ移動。",
                "Повторы, рекорды, видео, скачанные карты, скины и кэш. Enter: перенести в другую папку или на диск."
            ),
        )
        .words("save scores replays path сохранения рекорды реплеи путь")
        .edit_mode(TextEditMode::FolderPath),

        Item::CustomFolder => SettingDef::new(
            "custom_folder",
            Kind::Action,
            tr!(
                "taiko.rs maps folder",
                "taiko.rsの譜面フォルダ",
                "Папка карт taiko.rs"
            ),
            tr!(
                "Enter: open the folder of taiko.rs's own maps (custom sets from the website, your editor maps), kept apart from osu!'s Songs folder.",
                "Enter: taiko.rs独自の譜面 (サイトのカスタムセット、エディターの譜面) のフォルダを開く。osu!のSongsフォルダとは別です。",
                "Enter: открыть папку карт самого taiko.rs (кастомные сеты с сайта, карты из редактора), отдельно от папки Songs osu!."
            ),
        )
        .words("custom maps tko editor website folder кастомные карты редактор сайт папка"),

        Item::MoveCustomMaps => SettingDef::new(
            "move_custom_maps",
            Kind::Action,
            tr!(
                "Move taiko.rs maps out of osu!",
                "taiko.rsの譜面をosu!から移動",
                "Перенести карты taiko.rs из osu!"
            ),
            tr!(
                "Enter: move the website's custom sets, editor maps and .tko sets an older taiko.rs put in osu!'s Songs folder into the taiko.rs maps folder. osu!'s own sets stay; scores and replays follow.",
                "Enter: 古いtaiko.rsがosu!のSongsフォルダに置いたカスタムセット、エディターの譜面、.tkoセットをtaiko.rsの譜面フォルダに移動します。osu!のセットはそのまま、スコアとリプレイはついてきます。",
                "Enter: перенести кастомные сеты с сайта, карты из редактора и сеты .tko, которые старый taiko.rs положил в папку Songs osu!, в папку карт taiko.rs. Сеты osu! остаются, рекорды и реплеи переезжают вместе с картами."
            ),
        )
        .words("custom maps move migrate osu songs folder кастомные карты перенести папка"),

        Item::MoveCustomBack => SettingDef::new(
            "move_custom_back",
            Kind::Action,
            tr!("Move them back to osu!", "osu!に戻す", "Вернуть их в osu!"),
            tr!(
                "Enter: move what was moved out of osu!'s Songs folder back there.",
                "Enter: osu!のSongsフォルダから移動したものを元に戻します。",
                "Enter: вернуть перенесённое из папки Songs osu! обратно."
            ),
        )
        .words("custom maps move migrate osu songs folder кастомные карты перенести папка"),

        Item::MasterVolume => SettingDef::new(
            "master_volume",
            Kind::Value,
            tr!("Master volume", "全体の音量", "Общая громкость"),
            tr!(
                "Scales music and hitsounds. Anywhere: hold Alt and scroll the mouse wheel.",
                "音楽とヒット音の音量。どこでも: Altを押しながらマウスホイール。",
                "Громкость музыки и хитсаундов. Везде: Alt и колесо мыши."
            ),
        )
        .words("sound loud quiet mute audio звук громко тихо мьют ミュート 静音")
        .binding(percent_binding!(master_volume, false)),

        Item::MusicVolume => SettingDef::new(
            "music_volume",
            Kind::Value,
            tr!("Music volume", "音楽の音量", "Громкость музыки"),
            tr!(
                "Left / Right to adjust.",
                "左 / 右で調整。",
                "Влево / вправо — изменить."
            ),
        )
        .words("sound loud quiet mute audio звук громко тихо мьют ミュート 静音")
        .binding(percent_binding!(music_volume, false)),

        Item::UnfocusedVolume => SettingDef::new(
            "unfocused_volume",
            Kind::Value,
            tr!(
                "Volume in the background",
                "バックグラウンドの音量",
                "Громкость в фоне"
            ),
            tr!(
                "How loud the game stays while another window has focus. 100% doesn't change it.",
                "別のウィンドウを使っている間の音量です。100%で変わりません。",
                "Насколько громкой остаётся игра, пока активно другое окно. 100% ничего не меняет."
            ),
        )
        .words("quiet alt tab focus background window lower тихо фон окно")
        .binding(percent_binding!(unfocused_volume, true)),

        Item::FxVolume => SettingDef::new(
            "fx_volume",
            Kind::Value,
            tr!("Hitsound volume", "ヒット音の音量", "Громкость хитсаундов"),
            tr!(
                "Left / Right to adjust.",
                "左 / 右で調整。",
                "Влево / вправо — изменить."
            ),
        )
        .words("sound loud quiet mute audio звук громко тихо мьют ミュート 静音")
        .binding(percent_binding!(fx_volume, false)),

        Item::AudioBuffer => SettingDef::new(
            "audio_buffer",
            Kind::List,
            tr!("Audio buffer", "オーディオバッファ", "Аудиобуфер"),
            tr!(
                "Smaller = less audio latency; raise it if you hear crackling.",
                "小さいほど音の遅延が少ない。ノイズが聞こえたら上げます。",
                "Меньше = меньше задержка звука; увеличьте, если трещит."
            ),
        )
        .words("latency lag crackle stutter wasapi задержка лаг треск заикание"),

        Item::BackgroundDim => SettingDef::new(
            "background_dim",
            Kind::Value,
            tr!("Background dim", "背景の暗さ", "Затемнение фона"),
            tr!(
                "How dark the map background is during play. 100% hides it.",
                "プレイ中の譜面の背景の暗さ。100%で見えなくなります。",
                "Насколько тёмен фон карты в игре. 100% прячет его."
            ),
        )
        .heading(tr!("Background", "背景", "Фон"))
        .words("background dark brightness фон темнее яркость")
        .binding(percent_binding!(bg_dim, true)),

        Item::BackgroundDimBlack => SettingDef::new(
            "background_dim_black",
            Kind::Toggle,
            tr!("Dim to black", "黒まで暗くする", "Затемнять до чёрного"),
            tr!(
                "On: in songs the background dims to pure black, and is black when there's none. Off: the interface's grey.",
                "オン: 曲中の背景は真っ黒まで暗くなり、背景がなければ黒。オフ: インターフェースの灰色。",
                "Вкл: в песне фон темнеет до чёрного и чёрный, если фона нет. Выкл: серый цвет интерфейса."
            ),
        )
        .words("background dark brightness фон темнее яркость")
        .binding(bool_binding!(bg_dim_black)),

        Item::PresentMode => SettingDef::new(
            "present_mode",
            Kind::List,
            tr!(
                "Present mode (gameplay)",
                "表示モード (プレイ中)",
                "Режим вывода (в игре)"
            ),
            tr!(
                "Used during songs. vsync is smoothest on Wayland; mailbox/immediate add judder.",
                "曲中に使います。Waylandではvsyncが一番なめらか。mailbox/immediateはカクつきます。",
                "Для песен. На Wayland плавнее всего vsync; mailbox/immediate дёргаются."
            ),
        )
        .words("vsync mailbox immediate fifo tearing фреймрейт разрывы"),

        Item::Renderer => SettingDef::new(
            "renderer",
            Kind::List,
            tr!("Renderer", "レンダラー", "Рендер"),
            tr!(
                "What draws the game: picking one restarts it. If it closes right after starting or crashes, try another: Vulkan or DirectX 12 on Windows (Auto picks DirectX 12). OpenGL always uses vsync on Linux.",
                "ゲームを描くグラフィックスAPI: 選ぶと再起動します。起動直後に閉じたりクラッシュしたら別のものを: WindowsならVulkanかDirectX 12 (自動ではDirectX 12)。LinuxのOpenGLは常に垂直同期です。",
                "Чем рисуется игра: при выборе она перезапустится. Если она закрывается сразу после запуска или вылетает, попробуй другой: на Windows Vulkan или DirectX 12 (Авто выбирает DirectX 12). OpenGL на Linux всегда с vsync."
            ),
        )
        .words("renderer graphics api vulkan directx dx12 opengl metal crash gpu рендер графика вулкан директ вылет краш видеокарта"),

        Item::MenuVsync => SettingDef::new(
            "menu_vsync",
            Kind::Toggle,
            tr!("Menus use vsync", "メニューは垂直同期", "Vsync в меню"),
            tr!(
                "Everything but playing a song uses vsync: song select (and its autoplay preview), settings, results, replays and autoplay.",
                "曲のプレイ以外は垂直同期: 選曲 (とオートのプレビュー)、設定、リザルト、リプレイ、オート。",
                "Всё, кроме игры, с vsync: выбор песни (и превью автоплея), настройки, итоги, повторы и автоплей."
            ),
        )
        .words("vsync mailbox immediate fifo tearing фреймрейт разрывы")
        .binding(bool_binding!(menu_vsync)),

        Item::HalfResolution => SettingDef::new(
            "half_resolution",
            Kind::Toggle,
            tr!("Half resolution", "半分の解像度", "Половинное разрешение"),
            tr!(
                "Draw at half resolution, scaled up exactly 2x: chunky, crisp pixels and a quarter of the GPU work. For high-DPI screens.",
                "半分の解像度で描き、ちょうど2倍に拡大: くっきり大きな画素、GPUの負荷は1/4。高DPIの画面向け。",
                "Рисовать в половинном разрешении и растягивать ровно в 2x: чёткие крупные пиксели, четверть работы GPU."
            ),
        )
        .words("performance weak gpu lag производительность слабый лаги")
        .binding(bool_binding!(half_resolution)),

        Item::FpsCap => SettingDef::new(
            "fps_cap",
            Kind::Value,
            tr!("FPS cap", "FPSの上限", "Ограничение FPS"),
            tr!(
                "mailbox/immediate only. A few times your refresh rate is plenty.",
                "mailbox/immediateのみ。リフレッシュレートの数倍で十分です。",
                "Только mailbox/immediate. Хватит нескольких частот обновления экрана."
            ),
        )
        .words("fps framerate limit lag фпс кадры лимит"),

        Item::ShowFps => SettingDef::new(
            "show_fps",
            Kind::List,
            tr!("FPS overlay", "FPSの表示", "Счётчик FPS"),
            tr!(
                "FPS readout in the corner: off, simple (FPS only), or detailed (frame time, worst frame, mode). Shortcut: F10.",
                "隅のFPS表示: オフ、シンプル（FPSのみ）、詳細（フレーム時間・最悪値・モード）。ショートカット: F10。",
                "Счётчик FPS в углу: выкл, простой (только FPS) или подробный (время кадра, пик, режим). Клавиша: F10."
            ),
        )
        .words("fps framerate counter фпс кадры счетчик")
        .binding(enum_binding!(config::FpsOverlay, show_fps)),

        Item::SelectInfo => SettingDef::new(
            "select_info",
            Kind::Toggle,
            tr!("Library info", "ライブラリ情報", "Инфо о библиотеке"),
            tr!(
                "Song select shows how many songs and maps there are, and the graphics and audio devices at the bottom.",
                "選曲画面に曲と譜面の数、下にグラフィックとオーディオのデバイスを表示。",
                "Выбор песни показывает число песен и карт, а внизу видеокарту и аудиоустройство."
            ),
        )
        .words("songs maps count device gpu status info песни карты число видеокарта инфо")
        .binding(bool_binding!(select_info)),

        Item::ClearLamps => SettingDef::new(
            "clear_lamps",
            Kind::Toggle,
            tr!("Clear lamps", "クリアランプ", "Лампы прохождения"),
            tr!(
                "Song select shows a coloured lamp by each chart: failed, cleared, full combo or 100%. Adds the Progress panel and random picks of unplayed (Ctrl+F2) or failed (Ctrl+Shift+F2) charts.",
                "選曲画面で各譜面にクリアランプ (失敗・クリア・フルコンボ・100%) を表示。進捗パネルと未プレイ (Ctrl+F2)・失敗 (Ctrl+Shift+F2) 譜面のランダム選択も使えます。",
                "Выбор песни показывает цветную лампу у каждой карты: провал, пройдена, фулл комбо или 100%. Добавляет панель «Прогресс» и случайный выбор несыгранных (Ctrl+F2) или проваленных (Ctrl+Shift+F2) карт."
            ),
        )
        .words("clear lamp fail pass full combo fc progress random unplayed лампа провал пройдено фулл комбо прогресс несыгранные"),

        Item::OriginalNames => SettingDef::new(
            "original_names",
            Kind::Toggle,
            tr!("Original names", "原語の曲名", "Названия в оригинале"),
            tr!(
                "Show songs' titles and artists in their own script (Russian, Japanese...) where the map has them. Off: romanised, as osu! lists them.",
                "譜面にあれば、曲名とアーティストを原語の文字 (日本語、ロシア語など) で表示します。オフ: osu!と同じくローマ字で。",
                "Показывать названия и исполнителей на языке оригинала (русском, японском...), если они есть в карте. Выкл.: латиницей, как в списках osu!."
            ),
        )
        .words("unicode romanised romaji original language title artist names metadata cyrillic japanese оригинал язык названия исполнитель латиница кириллица японский")
        .binding(bool_binding!(original_names)),

        Item::CardFade => SettingDef::new(
            "card_fade",
            Kind::List,
            tr!(
                "Card colour fade",
                "カードの色フェード",
                "Угасание цвета карточек"
            ),
            tr!(
                "Song select's cards: their picture's colour fades to grey towards one side, keeping it on the other.",
                "選曲画面のカード: 画像の色が片側へ向かってグレーになり、反対側は色のまま。",
                "Карточки в выборе песен: цвет картинки к одному краю уходит в серый, у другого остаётся."
            ),
        )
        .words("saturation gradient grey gray colour color card насыщенность градиент серый цвет карточка")
        .binding(enum_binding!(config::CardFade, card_fade)),

        Item::Animations => SettingDef::new(
            "animations",
            Kind::Toggle,
            tr!("UI animations", "UIのアニメーション", "Анимации интерфейса"),
            tr!(
                "Menu motion: screen fades, sliding highlights, opening lists, results count-up. Gameplay is unaffected.",
                "メニューの動き: 画面のフェード、ハイライトの移動、リストの開閉、リザルトのカウント。プレイは変わりません。",
                "Движение меню: переходы, скользящая подсветка, списки, отсчёт итогов. На игру не влияет."
            ),
        )
        .words("effects motion эффекты движение")
        .binding(bool_binding!(animations)),

        Item::Splash => SettingDef::new(
            "splash",
            Kind::Toggle,
            tr!("Startup splash", "起動画面", "Заставка при запуске"),
            tr!(
                "The animated intro when taiko.rs starts (any key or click skips it).",
                "taiko.rs起動時のアニメーション (キーかクリックで飛ばせます)。",
                "Анимация при запуске taiko.rs (любая клавиша или клик пропускает)."
            ),
        )
        .heading(tr!("Startup", "起動", "Запуск"))
        .words("intro startup tutorial заставка запуск обучение")
        .binding(bool_binding!(splash)),

        Item::EpilepsyWarning => SettingDef::new(
            "epilepsy_warning",
            Kind::Toggle,
            tr!(
                "Epilepsy warning",
                "光過敏性発作の注意",
                "Предупреждение об эпилепсии"
            ),
            tr!(
                "A warning about flashing lights before anything else when taiko.rs starts (any key or click closes it).",
                "taiko.rs起動時に最初に出る、点滅する光についての注意 (キーかクリックで閉じます)。",
                "Предупреждение о мигающем свете в самом начале при запуске taiko.rs (любая клавиша или клик закрывает)."
            ),
        )
        .words("epilepsy photosensitive seizure flashing lights startup warning эпилепсия вспышки мигание предупреждение запуск")
        .binding(bool_binding!(epilepsy_warning)),

        Item::LegacyMenu => SettingDef::new(
            "legacy_menu",
            Kind::Toggle,
            tr!("Legacy menu", "旧メニュー", "Старое меню"),
            tr!(
                "Song select as 1.0 drew it: a list of rows, the details beside it, Mods, Random and Play under them, and no camera move from the main menu.",
                "1.0の選曲画面: 行のリスト、その横に詳細、下にMod・ランダム・プレイ。メインメニューからのカメラ移動はありません。",
                "Выбор песни как в 1.0: список строк, рядом детали, под ними Моды, Случайная и Играть, без перелёта камеры из главного меню."
            ),
        )
        .heading(tr!("Main menu", "メインメニュー", "Главное меню"))
        .words("old classic 1.0 song select list rows старый классика выбор песни список строки"),

        Item::MenuNotes => SettingDef::new(
            "menu_notes",
            Kind::Toggle,
            tr!(
                "Notes behind the main menu",
                "メインメニューの背景のノーツ",
                "Ноты за главным меню"
            ),
            tr!(
                "The playing song's notes drift along routes behind the main menu, one for each Multiverse universe.",
                "再生中の曲のノーツが、Multiverseのユニバースごとの道筋を流れていきます。",
                "Ноты играющей песни плывут по маршрутам за главным меню, по одному на вселенную Multiverse."
            ),
        )
        .words("background multiverse route фон мультиверс маршрут")
        .binding(bool_binding!(menu_notes)),

        Item::MenuNotesDim => SettingDef::new(
            "menu_notes_dim",
            Kind::Value,
            tr!(
                "Menu lane notes dim",
                "メニューのレーンのノーツの暗さ",
                "Затемнение нот на дорожке меню"
            ),
            tr!(
                "How faint the song's notes are on the main menu's lane. 100% hides them. The notes drifting behind the menu stay as they are.",
                "メインメニューのレーンを流れる曲のノーツの薄さ。100%で見えなくなります。背景を流れるノーツは変わりません。",
                "Насколько бледны ноты песни на дорожке главного меню. 100% прячет их. Ноты за меню не меняются."
            ),
        )
        .words("lane notes faint dark menu дорожка ноты бледнее меню")
        .binding(percent_binding!(menu_notes_dim, true)),

        Item::Letterbox => SettingDef::new(
            "letterbox",
            Kind::Toggle,
            tr!("Letterbox", "レターボックス", "Чёрные поля (letterbox)"),
            tr!(
                "In fullscreen, the whole game runs at a resolution of your own with black around it. Turning it on goes fullscreen.",
                "フルスクリーンで、ゲーム全体を好きな解像度で動かし、周りを黒くします。オンにするとフルスクリーンになります。",
                "В полном экране вся игра идёт в своём разрешении, а вокруг чёрное. Включение переводит в полный экран."
            ),
        )
        .heading(tr!("Black bars", "黒帯", "Чёрные поля"))
        .words("resolution custom black bars driver window разрешение кастомное черные полосы окно драйвер")
        .visibility(Visibility::DesktopOnly),

        Item::LetterboxSize => SettingDef::new(
            "letterbox_size",
            Kind::List,
            tr!(
                "Letterbox resolution",
                "レターボックスの解像度",
                "Разрешение с полями"
            ),
            tr!(
                "Every resolution the monitor reports, custom ones from the graphics driver too, or type your own.",
                "モニターが報告するすべての解像度 (ドライバーで追加したものも含む)。自分で入力もできます。",
                "Все разрешения, что отдаёт монитор, включая кастомные из драйвера. Или введите своё."
            ),
        )
        .words("resolution custom black bars driver window разрешение кастомное черные полосы окно драйвер")
        .visibility(Visibility::DesktopOnly)
        .edit_mode(TextEditMode::Value),

        Item::LetterboxX => SettingDef::new(
            "letterbox_x",
            Kind::Value,
            tr!(
                "Letterbox position: sideways",
                "レターボックスの位置: 横",
                "Положение: по горизонтали"
            ),
            tr!(
                "Where the game sits between the sides of the screen: -100 left, 0 the middle, 100 right.",
                "画面の左右のどこに置くか: -100 左、0 中央、100 右。",
                "Где игра стоит по ширине экрана: -100 слева, 0 по центру, 100 справа."
            ),
        )
        .words("resolution custom black bars driver window разрешение кастомное черные полосы окно драйвер")
        .visibility(Visibility::DesktopOnly),

        Item::LetterboxY => SettingDef::new(
            "letterbox_y",
            Kind::Value,
            tr!(
                "Letterbox position: up and down",
                "レターボックスの位置: 縦",
                "Положение: по вертикали"
            ),
            tr!(
                "Where the game sits between the top and the bottom: -100 top, 0 the middle, 100 bottom.",
                "画面の上下のどこに置くか: -100 上、0 中央、100 下。",
                "Где игра стоит по высоте экрана: -100 сверху, 0 по центру, 100 снизу."
            ),
        )
        .words("resolution custom black bars driver window разрешение кастомное черные полосы окно драйвер")
        .visibility(Visibility::DesktopOnly),

        Item::ResetMapOffsets => SettingDef::new(
            "reset_map_offsets",
            Kind::Action,
            tr!(
                "Reset map offsets",
                "譜面のオフセットをリセット",
                "Сбросить оффсеты карт"
            ),
            tr!(
                "Clears the offset each map has of its own, back to just the audio offset. Press twice. They're kept in map_offsets.backup.tsv.",
                "譜面ごとのオフセットを消して、全体のオフセットだけに戻します。2回押してください。map_offsets.backup.tsvに残ります。",
                "Убирает оффсеты отдельных карт, остаётся только общий. Нажмите дважды. Копия остаётся в map_offsets.backup.tsv."
            ),
        )
        .words("latency timing задержка тайминг"),

        Item::Guide => SettingDef::new(
            "guide",
            Kind::Action,
            tr!("First steps guide", "はじめてのガイド", "Первые шаги"),
            tr!(
                "The whole guide: the drum, the offset, songs, mods and every key worth knowing. The first launch shows a short part of it.",
                "ガイドの全ページ: 太鼓、オフセット、曲、Mod、覚えておきたいキーのすべて。初回起動時はその一部だけを表示します。",
                "Весь гид: барабан, оффсет, песни, моды и все полезные клавиши. При первом запуске показывается его короткая часть."
            ),
        )
        .words("intro startup tutorial help hotkeys shortcuts keys заставка запуск обучение помощь горячие клавиши"),

        Item::CheckUpdates => SettingDef::new(
            "check_updates",
            Kind::Toggle,
            tr!("Check at startup", "起動時に確認", "Проверять при запуске"),
            tr!(
                "Look for a newer build each time taiko.rs starts and install it straight away (the game restarts by itself once you're in a menu), and for newer versions of the songs you pick on osu!.",
                "起動のたびに新しいビルドを探してすぐに入れ (メニューにいるときに自動で再起動します)、選んだ曲のosu!での新しい版も探します。",
                "Искать новую сборку при каждом запуске и сразу ставить её (игра перезапустится сама, когда вы в меню), а также новые версии выбранных песен на osu!."
            ),
        )
        .words("version release dev latest версия релиз новое")
        .binding(bool_binding!(check_updates)),

        Item::UpdateChannel => SettingDef::new(
            "update_channel",
            Kind::List,
            tr!("Build channel", "ビルドのチャンネル", "Канал сборок"),
            tr!(
                "dev: test builds that haven't reached everyone yet (may break). Switch, then Update installs that channel's build.",
                "dev: まだ全員に届いていない試験ビルド (壊れるかも)。切り替えてからアップデートでそのビルドを入れます。",
                "dev: тестовые сборки, ещё не для всех (могут сломаться). Переключите, и Обновление поставит сборку канала."
            ),
        )
        .heading(tr!("Updates", "アップデート", "Обновления"))
        .words("version release dev latest версия релиз новое"),

        Item::Update => SettingDef::new(
            "update",
            Kind::Action,
            tr!("Update", "アップデート", "Обновление"),
            tr!(
                "Enter: look for a newer build, or install it (Ctrl+U in any menu). taiko.rs restarts into it.",
                "Enter: 新しいビルドを探す、または入れる (どのメニューでもCtrl+U)。taiko.rsが再起動します。",
                "Enter: найти новую сборку или поставить её (Ctrl+U в любом меню). taiko.rs перезапустится."
            ),
        )
        .words("version release dev latest версия релиз новое"),

        Item::Changelog => SettingDef::new(
            "changelog",
            Kind::Action,
            tr!("What's new", "更新内容", "Что нового"),
            tr!(
                "Enter: the latest changes. They also show by themselves after an update.",
                "Enter: 最新の変更点。アップデート後にも自動で表示されます。",
                "Enter: последние изменения. После обновления они показываются сами."
            ),
        )
        .words("version release dev latest версия релиз новое"),

        Item::KrokodilKoban => SettingDef::new(
            "krokodil_koban",
            Kind::Action,
            tr!(
                "krokodil_koban mode",
                "krokodil_kobanモード",
                "Режим krokodil_koban"
            ),
            "",
        )
        .visibility(Visibility::KrokodilOnly),

        Item::Advanced(_) => SettingDef::new(
            "advanced",
            Kind::Toggle,
            tr!(
                "Show advanced settings",
                "詳細設定を表示",
                "Показать дополнительные"
            ),
            tr!(
                "The rarely needed settings of this section, under this row while it's on. The search finds them either way.",
                "このセクションのあまり使わない設定。オンの間この下に表示されます。検索ではいつでも見つかります。",
                "Редко нужные настройки этого раздела: видны под этой строкой, пока она включена. Поиск находит их всегда."
            ),
        )
        .heading(tr!("Advanced", "詳細設定", "Дополнительно"))
        .words("more expert technical hidden extra ещё эксперт технические скрытые"),

        Item::HitFlash => SettingDef::new(
            "hit_flash",
            Kind::Toggle,
            tr!("Hit flash", "ヒット時の光", "Вспышка при попадании"),
            tr!(
                "The coloured glow on the hit target as a note is hit (OKs light it up orange). Off: none.",
                "ノーツを叩いたときの判定枠の色付きの光 (OKはオレンジ)。オフ: 光りません。",
                "Цветное свечение мишени при попадании (на OK — оранжевое). Выкл.: без него."
            ),
        )
        .words("effects flash эффекты вспышки")
        .binding(bool_binding!(hit_flash)),

        Item::HitFlyStyle => SettingDef::new(
            "hit_fly_style",
            Kind::List,
            tr!("Hit animation", "ヒット時の動き", "Анимация попаданий"),
            tr!(
                "How hit notes animate off the drum: arc up, arc right toward the gauge, straight to the top-left corner, bounce and drop, pop in place, or off.",
                "叩いたノーツの動き: 上へ弧を描く、ゲージへ向けて右へ弧を描く、左上へ真っ直ぐ飛ぶ、跳ねて落ちる、その場で拡大、またはオフ。",
                "Как ведут себя сбитые ноты: дуга вверх, дуга вправо к шкале, прямо в левый верхний угол, отскок с падением, вспышка на месте или выкл."
            ),
        )
        .words("hit animation fly arc right linear corner bounce drop gravity pop burst notes effects анимация попадание вылет дуга вправо прямо угол отскок падение вспышка")
        .binding(enum_binding!(config::HitFlyStyle, hit_fly_style)),

        Item::Fullscreen => SettingDef::new(
            "fullscreen",
            Kind::Toggle,
            tr!("Fullscreen", "フルスクリーン", "Полный экран"),
            tr!(
                "F11 or Alt+Enter. Rebind in Input > Fullscreen.",
                "F11 または Alt+Enter。入力設定で変更できます。",
                "F11 или Alt+Enter. Переназначение: Ввод > Полный экран."
            ),
        )
        .words("resolution borderless windowed разрешение окно"),

        Item::WindowSize => SettingDef::new(
            "window_size",
            Kind::List,
            tr!("Window size", "ウィンドウのサイズ", "Размер окна"),
            tr!(
                "Enter: pick a size (or type one); Left/Right: the next size. Dragging the window's edges works too.",
                "Enter: サイズを選ぶ (入力も可)。左/右: 次のサイズ。ウィンドウの端のドラッグでも変えられます。",
                "Enter: выбрать размер (или ввести); влево/вправо: следующий. Можно тянуть края окна."
            ),
        )
        .words("resolution borderless windowed разрешение окно")
        .edit_mode(TextEditMode::Value),

        Item::DiscordPresence => SettingDef::new(
            "discord_presence",
            Kind::Toggle,
            tr!("Discord status", "Discordのステータス", "Статус в Discord"),
            tr!(
                "Show the map you're playing, your lobby or who you spectate in your Discord status.",
                "Discordのステータスに、プレイ中の譜面、ロビー、観戦相手を表示します。",
                "Показывать в статусе Discord карту, лобби или того, кого вы смотрите."
            ),
        )
        .heading(tr!("Privacy", "プライバシー", "Приватность"))
        .words("rich presence статус")
        .binding(bool_binding!(discord_presence)),

        Item::IdleScreen => SettingDef::new(
            "idle_screen",
            Kind::List,
            tr!("Idle screen", "待機画面", "Экран бездействия"),
            tr!(
                "After this long without a key, click or move, menus fade away and the song's disc turns over the blurred background. Anything brings them back.",
                "この時間キー・クリック・マウス操作がないと、メニューが消えてぼかした背景の上で曲のディスクが回ります。何か操作すれば戻ります。",
                "Если столько времени не нажимать клавиши и не двигать мышь, меню исчезает и диск песни крутится над размытым фоном. Любое действие всё вернёт."
            ),
        )
        .words("afk away screensaver idle timeout отошел заставка простой"),

        Item::CrashReports => SettingDef::new(
            "crash_reports",
            Kind::Toggle,
            tr!(
                "Send crash reports",
                "クラッシュレポートを送る",
                "Отправлять отчёты о вылетах"
            ),
            tr!(
                "After a crash, the next start sends its report to the developers: the build, the system, the graphics card and where it crashed. No account or folder names.",
                "クラッシュしたら、次の起動時にレポートを開発者に送ります: ビルド、システム、グラフィックカード、落ちた場所。アカウント名やフォルダ名は含みません。",
                "После вылета следующий запуск отправит отчёт разработчикам: сборку, систему, видеокарту и место вылета. Без имени аккаунта и папок."
            ),
        )
        .words("crash report bug telemetry вылет краш отчет баг"),

        Item::Skin => SettingDef::new(
            "skin",
            Kind::List,
            tr!("Skin", "スキン", "Скин"),
            tr!(
                "Enter opens the list. osu! skins from osu!'s or taiko.rs's Skins folder.",
                "Enterでリスト。osu!かtaiko.rsのSkinsフォルダにあるosu!のスキン。",
                "Enter открывает список. Скины osu! из папки Skins osu! или taiko.rs."
            ),
        )
        .words("theme notes look тема внешний вид ноты")
        .searchable(),

        Item::SkinFolder => SettingDef::new(
            "skin_folder",
            Kind::Action,
            tr!("Skins folder", "スキンのフォルダ", "Папка скинов"),
            tr!(
                "Enter: open taiko.rs's Skins folder. Drop .osk files there, then pick them above.",
                "Enter: taiko.rsのSkinsフォルダを開く。.oskファイルを置いて、上で選びます。",
                "Enter: открыть папку Skins taiko.rs. Положите туда файлы .osk и выберите выше."
            ),
        )
        .words("theme notes look тема внешний вид ноты"),

        Item::MapSkins => SettingDef::new(
            "map_skins",
            Kind::Toggle,
            tr!("Beatmap skins", "譜面のスキン", "Скины карт"),
            tr!(
                "Maps draw with the skin images in their own folder. Off: your skin everywhere. Right-click a song to turn one map's off.",
                "譜面のフォルダにあるスキン画像で描きます。オフ: 常に自分のスキン。曲を右クリックでその譜面だけオフ。",
                "Карты рисуются картинками скина из своей папки. Выкл.: всегда ваш скин. Правый клик по песне выключает скин одной карты."
            ),
        )
        .words("beatmap map skin gimmick disable карта скин отключить")
        .binding(bool_binding!(map_skins)),

        Item::NoteColours => SettingDef::new(
            "note_colours",
            Kind::List,
            tr!("Note colours", "ノーツの色", "Цвета нот"),
            tr!(
                "Dons' and kats' colours (Multiverse's universes have their own: M in the mod select).",
                "ドンとカッの色 (Multiverseの宇宙にはそれぞれの色: Mod選択でM)。",
                "Цвета донов и катов (у вселенных Multiverse свои: M в выборе модов)."
            ),
        )
        .heading(tr!("Colours", "色", "Цвета"))
        .words("color palette red blue цвет палитра красный синий"),

        Item::DonColour => SettingDef::new(
            "don_colour",
            Kind::Value,
            tr!("Don colour", "ドンの色", "Цвет дона"),
            tr!(
                "Enter: type a colour like #eb452c. Left/Right turn it round the colour wheel. Makes the colours your own.",
                "Enter: #eb452cのように色を入力。左/右で色相環を回します。自分だけの色になります。",
                "Enter: введите цвет вроде #eb452c. Влево/вправо крутят его по кругу. Цвета станут вашими."
            ),
        )
        .words("color palette red blue цвет палитра красный синий"),

        Item::KatColour => SettingDef::new(
            "kat_colour",
            Kind::Value,
            tr!("Kat colour", "カッの色", "Цвет ката"),
            tr!(
                "Enter: type a colour like #eb452c. Left/Right turn it round the colour wheel. Makes the colours your own.",
                "Enter: #eb452cのように色を入力。左/右で色相環を回します。自分だけの色になります。",
                "Enter: введите цвет вроде #eb452c. Влево/вправо крутят его по кругу. Цвета станут вашими."
            ),
        )
        .words("color palette red blue цвет палитра красный синий"),

        Item::Accent => SettingDef::new(
            "accent",
            Kind::List,
            tr!("UI colour", "UIの色", "Цвет интерфейса"),
            tr!(
                "The interface's accent; any but red tints the greys too. Left/Right: presets (or #rrggbb in the config).",
                "インターフェースのアクセント色。赤以外は灰色にも色が付きます。左/右: プリセット (設定ファイルで#rrggbbも可)。",
                "Акцент интерфейса; любой, кроме красного, подкрашивает и серые. Влево/вправо: пресеты (или #rrggbb в конфиге)."
            ),
        )
        .words("theme color hue тема цвет оттенок"),

        Item::AccentHue => SettingDef::new(
            "accent_hue",
            Kind::Value,
            tr!(
                "UI colour: fine tune",
                "UIの色: 微調整",
                "Цвет интерфейса: точно"
            ),
            tr!(
                "Left/Right: turn the UI colour round the colour wheel, for any colour in between.",
                "左/右: UIの色を色相環で回し、間のどんな色にもできます。",
                "Влево/вправо: крутить цвет интерфейса по цветовому кругу, для любого оттенка."
            ),
        )
        .words("theme color hue тема цвет оттенок"),

        Item::SeasonalTheme => SettingDef::new(
            "seasonal_theme",
            Kind::List,
            tr!("Seasonal theme", "季節のテーマ", "Сезонное оформление"),
            tr!(
                "Festive menu look (New Year / Winter): Santa hat, pixel snow, and background note garlands. Auto turns it on Dec 15 - Jan 15. Gameplay is unaffected.",
                "季節のメニュー装飾 (年末年始): サンタ帽、雪、背景ノーツのイルミネーション。自動は12月15日〜1月15日に有効。プレイは変わりません。",
                "Новогоднее оформление меню: шапка на логотипе и нотах, пиксельный снег и гирлянда из фоновых нот. «Авто» включает с 15 декабря по 15 января. На игру не влияет."
            ),
        )
        .words("seasonal new year winter christmas snow garland hat holiday новый год зима снег гирлянда шапка оформление")
        .binding(enum_binding!(season::SeasonalTheme, seasonal_theme)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::lang::Lang;
    use crate::settings::{ITEMS, SECTIONS};

    #[test]
    fn every_item_in_table_has_unique_id_and_valid_section() {
        let mut ids = HashSet::new();
        let mut items = HashSet::new();
        for &(section, item) in &ITEMS {
            assert!(
                SECTIONS.iter().any(|(name, _)| *name == section),
                "unknown section {section} for {item:?}"
            );
            assert!(
                SECTION_DEFS.iter().any(|s| s.id == section),
                "missing SectionDef for {section}"
            );
            let id = item_id(item);
            assert!(!id.is_empty(), "empty id for {item:?}");
            assert!(ids.insert(id.clone()), "duplicate setting id {id:?}");
            assert!(items.insert(format!("{item:?}")), "duplicate item {item:?}");
        }
        assert_eq!(SECTION_DEFS.len(), SECTIONS.len());
        for (def, &(id, _)) in SECTION_DEFS.iter().zip(SECTIONS.iter()) {
            assert_eq!(def.id, id);
            for l in Lang::ALL {
                assert!(!lang::with(l, def.name).is_empty());
                assert!(!lang::with(l, def.summary).is_empty());
            }
        }
    }

    #[test]
    fn registry_metadata_matches_kind_and_language_invariants() {
        for &(_, item) in &ITEMS {
            let def = describe(item);
            assert!(!def.label.is_empty(), "empty label for {item:?}");
            if item != Item::KrokodilKoban {
                assert!(!def.help.is_empty(), "empty help for {item:?}");
            }
            match def.binding {
                Binding::Bool { .. } => assert_eq!(def.kind, Kind::Toggle, "{item:?}"),
                Binding::Percent { .. } => {
                    assert_eq!(def.kind, Kind::Value, "{item:?}");
                    assert_eq!(def.edit_mode, TextEditMode::Value, "{item:?}");
                }
                Binding::Enum { .. } => assert_eq!(def.kind, Kind::List, "{item:?}"),
                Binding::Custom => {}
            }
            if def.kind == Kind::Value {
                assert_eq!(def.edit_mode, TextEditMode::Value, "{item:?}");
            }
        }
    }

    #[test]
    fn bool_percent_and_enum_bindings_round_trip() {
        for &(_, item) in &ITEMS {
            let def = describe(item);
            match def.binding {
                Binding::Bool { get, set } => {
                    let mut cfg = Config::default();
                    let before = get(&cfg);
                    set(&mut cfg, !before);
                    assert_eq!(get(&cfg), !before, "{item:?}");
                    set(&mut cfg, before);
                    assert_eq!(get(&cfg), before, "{item:?}");
                }
                Binding::Percent { get, set, .. } => {
                    let mut cfg = Config::default();
                    let before = get(&cfg);
                    assert!((0.0..=1.0).contains(&before), "{item:?} default {before}");
                    set(&mut cfg, 0.35);
                    assert!((get(&cfg) - 0.35).abs() < 1e-6, "{item:?}");
                    set(&mut cfg, before);
                    assert!((get(&cfg) - before).abs() < 1e-6, "{item:?}");
                }
                Binding::Enum {
                    value,
                    step,
                    choices,
                    pick,
                } => {
                    let mut cfg = Config::default();
                    let (names, current) = choices(&cfg);
                    assert!(names.len() >= 2, "{item:?} has <2 choices");
                    let start = current.expect("current choice");
                    assert_eq!(names[start], value(&cfg), "{item:?}");
                    step(&mut cfg, 1);
                    let (_, after_step) = choices(&cfg);
                    assert_eq!(after_step, Some((start + 1) % names.len()), "{item:?}");
                    pick(&mut cfg, start);
                    let (_, restored) = choices(&cfg);
                    assert_eq!(restored, Some(start), "{item:?}");
                }
                Binding::Custom => {}
            }
        }
    }
}
