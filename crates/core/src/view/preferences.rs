mod system_info;
mod number;
pub(super) use number::BookPad;
use std::path::Path;
use crate::color::WHITE;
use crate::context::Context;
use crate::device::CURRENT_DEVICE;
use crate::font::Fonts;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::{CycleDir, Dir, Rectangle};
use crate::gesture::GestureEvent;
use crate::input::{ButtonCode, ButtonStatus, DeviceEvent};
use crate::settings::{SETTINGS_PATH, RotationLock};
use crate::settings::controls::{Action, Binding};
use crate::settings::preferences::{self, Preference, Value};
use crate::unit::scale_by_dpi;
use super::{Bus, EntryId, Event, Hub, Id, ID_FEEDER, RenderData, RenderQueue, View, ViewId, SMALL_BAR_HEIGHT};
use super::button::Button;
use super::notification::Notification;
use super::top_bar::TopBar;
use super::common::{add_pagination, toggle_main_menu, toggle_battery_menu, toggle_clock_menu};

const SECTIONS: &[&str] = &["Display", "Power", "Reading", "Library", "Controls", "System"];

use Binding::*;
const CONTROL_GROUPS: &[(&str, &[Binding])] = &[
    ("Taps", &[TapNorthWest, TapNorth, TapNorthEast, TapWest, TapCenter, TapEast,
               TapSouthWest, TapSouth, TapSouthEast]),
    ("Swipes", &[SwipeWest, SwipeEast, SwipeNorth, SwipeSouth, SlantedNorthWest,
                 SlantedNorthEast, SlantedSouthWest, SlantedSouthEast]),
    ("Text selection", &[HoldShort, HoldLong]),
    ("Drawn gestures", &[ArrowWest, ArrowEast, ArrowNorth, ArrowSouth, CornerNorthWest,
                         CornerNorthEast, CornerSouthWest, CornerSouthEast, Cross, Diamond]),
    ("Two-finger swipes and arrows", &[MultiSwipeWest, MultiSwipeEast, MultiSwipeNorth, MultiSwipeSouth,
                                      MultiArrowWest, MultiArrowEast, MultiArrowNorth, MultiArrowSouth]),
    ("Two-finger corners and rotation", &[MultiCornerNorthWest, MultiCornerNorthEast,
                                          MultiCornerSouthWest, MultiCornerSouthEast, Rotate]),
    ("Pinch and spread", &[PinchHorizontal, PinchVertical, PinchDiagonal, SpreadHorizontal,
                           SpreadVertical, SpreadDiagonal]),
    ("Page buttons", &[Backward, Forward, HoldBackward, HoldForward]),
    ("Touch zones", &[]),
    ("Shortcuts", &[GlobalRefresh, GlobalScreenshot, GlobalLight]),
];

const ACTION_GROUPS: &[(&str, &[Action])] = &[
    ("Pages and chapters", &[Action::PreviousPage, Action::NextPage, Action::PreviousChapter,
                             Action::NextChapter, Action::FirstPage, Action::LastPage,
                             Action::GoToPage, Action::TableOfContents]),
    ("Bookmarks and annotations", &[Action::ToggleBookmark, Action::PreviousBookmark,
                                     Action::NextBookmark, Action::PreviousAnnotation, Action::NextAnnotation]),
    ("Reading and display", &[Action::ToggleBars, Action::Search, Action::ToggleFrontlight,
                              Action::ToggleInverted, Action::ToggleDithered, Action::Refresh]),
    ("Apps and shortcuts", &[Action::Settings, Action::Notes, Action::Gallery, Action::Screenshot, Action::Back]),
];

struct Row {
    title: String,
    event: Option<Event>,
    value: Option<String>,
    mark: Option<&'static str>,
    free_fraction: Option<f32>,
}

impl Row {
    fn info(title: &str, value: String) -> Self {
        Self { free_fraction: None, title: title.into(), event: None, value: Some(value), mark: None }
    }

    fn select(title: impl Into<String>, entry: EntryId) -> Self {
        Self { free_fraction: None, title: title.into(), event: Some(Event::Select(entry)), value: None, mark: Some("angle-right-small") }
    }
}

pub struct Preferences {
    info: bool,
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    section: Option<u8>,
    group: Option<usize>,
    choice: Option<Preference>,
    action_group: Option<usize>,
    page: usize,
    pages: usize,
    section_page: usize,
    return_page: usize,
    choice_page: usize,
    editor: number::Editor,
}

fn texts(values: &[&str]) -> Vec<(String, Value)> {
    values.iter().map(|v| (v.to_string(), Value::Text(v.to_string()))).collect()
}

impl Preferences {
    pub fn new(rect: Rectangle, rq: &mut RenderQueue, context: &mut Context) -> Self {
        Self::build(rect, rq, context, false)
    }

    pub fn system_info(rect: Rectangle, rq: &mut RenderQueue, context: &mut Context) -> Self {
        Self::build(rect, rq, context, true)
    }

    fn build(rect: Rectangle, rq: &mut RenderQueue, context: &mut Context, info: bool) -> Self {
        if context.settings.frontlight { context.settings.frontlight_levels = context.frontlight.levels(); }
        context.settings.inverted = context.fb.inverted();
        let mut view = Self { info, id: ID_FEEDER.next(), rect, children: Vec::new(),
            section: None, group: None, choice: None, action_group: None,
            page: 0, pages: 0, section_page: 0, return_page: 0, editor: Default::default(), choice_page: 0 };
        view.rebuild(rq, context);
        view
    }

    fn items(&self) -> Vec<Preference> {
        use Preference::*;
        match self.section {
            Some(0) => vec![SystemFont, Rotation, Refresh, RefreshInverted, Adaptive],
            Some(1) => vec![Sleep, SleepCover, PowerOff],
            Some(5) => vec![TimeFormat, SetTime, DateFormat, Keyboard, AutoShare],
            Some(2) => vec![FontFamily, FontSize, Margin, LineHeight, Alignment, IgnoreCss, Continuous],
            Some(3) => vec![Thumbnails, FirstColumn, SecondColumn, StartupImport, UsbImport, AddressBar, NavigationBar],
            Some(4) => match self.group {
                Some(i) if CONTROL_GROUPS[i].1.is_empty() => vec![StripWidth, CornerWidth],
                Some(i) => CONTROL_GROUPS[i].1.iter().copied()
                    .filter(|b| *b != GlobalLight || !matches!(CURRENT_DEVICE.model, crate::device::Model::ClaraHD))
                    .map(Bind).collect(),
                None => vec![ResetBindings],
            },
            _ => Vec::new(),
        }
    }

    fn options(&self, preference: Preference, context: &Context) -> Vec<(String, Value)> {
        use Preference::*;
        match preference {
            SetTime | Sleep | PowerOff | FontSize | Margin | LineHeight | Refresh | RefreshInverted | StripWidth | CornerWidth => Vec::new(),
            Adaptive | SleepCover | AutoShare | IgnoreCss | Continuous | Thumbnails |
            StartupImport | UsbImport | AddressBar | NavigationBar => vec![("Off".into(), Value::Bool(false)), ("On".into(), Value::Bool(true))],
            Rotation => if CURRENT_DEVICE.has_gyroscope() { texts(&["Automatic", "Portrait", "Landscape"]) }
                        else { texts(&["Portrait", "Landscape"]) },
            TimeFormat => vec![("24-hour".into(), Value::Text("%H:%M".into())), ("12-hour".into(), Value::Text("%I:%M %p".into()))],
            DateFormat => vec![("Long date".into(), Value::Text("%A, %B %-d, %Y".into())),
                              ("YYYY-MM-DD".into(), Value::Text("%Y-%m-%d".into())), ("DD/MM/YYYY".into(), Value::Text("%d/%m/%Y".into()))],
            Keyboard => context.keyboard_layouts.keys().map(|v| (v.clone(), Value::Text(v.clone()))).collect(),
            SystemFont => {
                let mut names = crate::font::family_names(&context.settings.reader.font_path).unwrap_or_default();
                names.extend(["Nunito", "Noto Serif", "Noto Sans", "Libertinus Serif"].map(String::from));
                names.into_iter().map(|name| (name.clone(), Value::Text(name))).collect()
            },
            FontFamily => {
                let mut names = crate::font::family_names("fonts").unwrap_or_default();
                names.extend(crate::font::family_names(&context.settings.reader.font_path).unwrap_or_default());
                names.insert(context.settings.reader.font_family.clone());
                names.into_iter().map(|v| (v.clone(), Value::Text(v))).collect()
            },
            Alignment => texts(&["Left", "Justify", "Center", "Right"]),
            FirstColumn => texts(&["Title and author", "File name"]),
            SecondColumn => texts(&["Progress", "Year"]),
            Bind(binding) => {
                let actions: Vec<_> = if binding.is_global() {
                    Action::ALL.iter().copied().filter(|action| action.is_global()).collect()
                } else if let Some(group) = self.action_group {
                    ACTION_GROUPS[group].1.to_vec()
                } else {
                    vec![Action::Default, Action::Disabled]
                };
                actions.into_iter().map(|action| {
                    let label = if action == Action::Default {
                        format!("{} (default)", binding.default_label(&context.settings))
                    } else {
                        action.label().to_string()
                    };
                    (label, Value::Action(action))
                }).collect()
            },
            ResetBindings => texts(&["Restore"]),
        }
    }

    fn rows(&self, context: &mut Context) -> Vec<Row> {
        if let Some(preference) = self.choice {
            let current = preference.current(&context.settings);
            let mut rows: Vec<_> = self.options(preference, context).into_iter().enumerate()
                .map(|(index, (mut text, value))| {
                    if matches!(value, Value::Number(_)) {
                        text = preference.value_label(&value);
                    }
                    let mut row = Row::select(text, EntryId::SettingsApply(index));
                    row.mark = (value == current).then_some("check_mark-small");
                    row
                }).collect();
            if matches!(preference, Preference::Bind(binding) if !binding.is_global()) && self.action_group.is_none() {
                if let Value::Action(action) = current {
                    if !matches!(action, Action::Default | Action::Disabled) {
                        rows.insert(0, Row::info("Current action", action.label().into()));
                    }
                }
                rows.extend(ACTION_GROUPS.iter().enumerate()
                    .map(|(i, (name, _))| Row::select(*name, EntryId::SettingsActions(i))));
            }
            return rows;
        }
        if self.section.is_none() {
            // Most-used reading options first, device settings last.
            return [2, 4, 0, 3, 1, 5].into_iter().map(|i| {
                Row::select(SECTIONS[i], EntryId::SettingsSection(i as u8))
            }).collect();
        }
        let mut rows = Vec::new();
        if self.section == Some(4) && self.group.is_none() {
            for i in [9, 8, 0, 1, 2, 3, 4, 5, 6, 7] {
                let (name, bindings) = CONTROL_GROUPS[i];
                if bindings.contains(&Backward) && !CURRENT_DEVICE.has_page_turn_buttons() { continue; }
                rows.push(Row::select(name, EntryId::SettingsGroup(i)));
            }
        }
        rows.extend(self.items().into_iter().enumerate().map(|(index, preference)| {
            let mut row = Row::select(preference.label(), EntryId::SettingsChoose(index));
            if preference != Preference::ResetBindings {
                let current = preference.current(&context.settings);
                // Read the selected family directly. Only scan font files in the picker.
                if matches!(preference, Preference::SystemFont | Preference::FontFamily) {
                    row.value = Some(current.label());
                    return row;
                }
                let options = self.options(preference, context);
                if !matches!(preference, Preference::Bind(_)) && options.len() == 2 {
                    row.mark = None;
                }
                row.value = Some(match (preference, &current) {
                    (Preference::Bind(binding), Value::Action(Action::Default)) =>
                        binding.default_label(&context.settings).to_string(),
                    (Preference::Bind(_), _) => preference.value_label(&current),
                    (Preference::TimeFormat, Value::Text(format)) if format == "%I:%M %P" => "12-hour".into(),
                    _ => options.into_iter().find(|(_, value)| *value == current)
                        .map_or_else(|| preference.value_label(&current), |(label, value)| {
                            if matches!(value, Value::Number(_)) { preference.value_label(&value) } else { label }
                        }),
                });
            }
            row
        }));
        rows
    }

    fn rebuild(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        self.children.clear();
        let rect = self.rect;
        let bar = scale_by_dpi(SMALL_BAR_HEIGHT, CURRENT_DEVICE.dpi) as i32;
        let row_height = if self.choice.is_some() { bar * 4 / 5 } else { bar };
        let title = if self.info { "System info" } else if let Some(group) = self.action_group {
            ACTION_GROUPS[group].0
        } else if let Some(preference) = self.choice {
            preference.label()
        } else if let Some(group) = self.group {
            CONTROL_GROUPS[group].0
        } else {
            self.section.map_or("Settings", |s| SECTIONS[s as usize])
        };
        self.children.push(Box::new(TopBar::new(rect![rect.min.x, rect.min.y, rect.max.x, rect.min.y + 2 * bar],
            Event::Back, title.to_string(), context)));

        let mut y = rect.min.y + 2 * bar;
        if let Some(range) = self.choice.and_then(number::range) {
            self.pages = 1;
            self.editor.keypad(range, rect, y, bar, &mut self.children);
            rq.add(RenderData::new(self.id, rect, UpdateMode::Gui));
            return;
        }
        let rows = if self.info { system_info::rows(context) } else { self.rows(context) };
        let available = rect.max.y - y;
        let row_height = if self.section.is_none() && !self.info { bar * 4 / 3 } else { row_height };
        // Avoid a second page when a small reduction keeps every target comfortably tappable.
        let fit = available / rows.len().max(1) as i32;
        let row_height = if self.info { fit.clamp(bar * 2 / 5, bar) } else { row_height.min(fit.max(bar * 4 / 5)) };
        let per_page = if rows.len() <= (available / row_height).max(1) as usize {
            rows.len().max(1)
        } else {
            ((available - bar) / row_height).max(1) as usize
        };
        self.pages = rows.len().div_ceil(per_page);
        self.page = self.page.min(self.pages.saturating_sub(1));
        for row in rows.into_iter().skip(self.page * per_page).take(per_page) {
            let bounds = rect![rect.min.x, y, rect.max.x, y + row_height];
            let disabled = row.event.is_none();
            let mut button = Button::new(bounds, row.event.unwrap_or(Event::Back), row.title)
                .list_row(row.mark).disabled(disabled);
            if let Some(value) = row.value {
                button = button.with_value(value);
            }
            if let Some(fraction) = row.free_fraction {
                button = button.with_meter(fraction);
            }
            self.children.push(Box::new(button));
            y += row_height;
        }

        add_pagination(&mut self.children,
            rect![rect.min.x, rect.max.y - bar, rect.max.x, rect.max.y], self.page, self.pages);
        rq.add(RenderData::new(self.id, rect, UpdateMode::Gui));
    }

    fn choose(&mut self, index: usize, hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        let Some(preference) = self.choice else { return; };
        let Some((_, value)) = self.options(preference, context).into_iter().nth(index) else { return; };
        self.apply_value(preference, value, hub, rq, context);
    }

    fn apply_value(&mut self, preference: Preference, value: Value, hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        let mut settings = context.settings.clone();
        if settings.frontlight { settings.frontlight_levels = context.frontlight.levels(); }
        settings.inverted = context.fb.inverted();
        let mut family = None;
        let result = preferences::apply(&mut settings, preference, &value)
            .and_then(|_| {
                if preference == Preference::SystemFont {
                    family = Some(crate::font::FontFamily::interface(&settings.system_font, &settings.reader.font_path)?);
                }
                Ok(())
            })
            .and_then(|_| preferences::save(&settings, Path::new(SETTINGS_PATH)));
        if let Err(error) = result {
            self.children.push(Box::new(Notification::new(format!("Couldn't save settings: {}", error), hub, rq, context)));
            return;
        }
        if let Some(font) = family { context.fonts.system = font; }
        context.settings = settings;
        if preference == Preference::Rotation {
            let rotation = match context.settings.rotation_lock {
                Some(RotationLock::Landscape) => Some(1), Some(RotationLock::Portrait) => Some(0), _ => None,
            };
            if let Some(rotation) = rotation { hub.send(Event::Select(EntryId::Rotate(CURRENT_DEVICE.from_canonical(rotation)))).ok(); }
        }
        if self.choice.take().is_some() {
            self.action_group = None;
            self.page = self.return_page;
        }
        self.rebuild(rq, context);
    }

    fn turn(&mut self, dir: CycleDir, rq: &mut RenderQueue, context: &mut Context) {
        let page = match dir {
            CycleDir::Previous => self.page.saturating_sub(1),
            CycleDir::Next => (self.page + 1).min(self.pages.saturating_sub(1)),
        };
        if page != self.page {
            self.page = page;
            self.rebuild(rq, context);
        }
    }
}

impl View for Preferences {
    fn handle_event(&mut self, event: &Event, _hub: &Hub, _bus: &mut Bus, rq: &mut RenderQueue, context: &mut Context) -> bool {
        match *event {
            Event::Select(EntryId::SettingsSection(section)) if (section as usize) < SECTIONS.len() => {
                self.section = Some(section); self.group = None; self.choice = None; self.action_group = None;
                self.page = 0; self.rebuild(rq, context); true
            },
            Event::Select(EntryId::SettingsGroup(group)) if self.section == Some(4) &&
                self.group.is_none() && self.choice.is_none() &&
                CONTROL_GROUPS.get(group).is_some_and(|(_, bindings)|
                    !bindings.contains(&Backward) || CURRENT_DEVICE.has_page_turn_buttons()) => {
                self.group = Some(group); self.section_page = self.page; self.page = 0; self.rebuild(rq, context); true
            },
            Event::Select(EntryId::SettingsActions(group)) if self.action_group.is_none() &&
                matches!(self.choice, Some(Preference::Bind(binding)) if !binding.is_global()) &&
                group < ACTION_GROUPS.len() => {
                self.action_group = Some(group); self.choice_page = self.page; self.page = 0; self.rebuild(rq, context); true
            },
            Event::Select(EntryId::SettingsChoose(index)) if self.choice.is_none() => {
                if let Some(preference) = self.items().get(index).copied() {
                    let options = if matches!(preference, Preference::SystemFont | Preference::FontFamily) {
                        Vec::new()
                    } else { self.options(preference, context) };
                    // Reading bindings show two quick actions alongside the full action categories.
                    if !matches!(preference, Preference::Bind(_)) && options.len() == 2 {
                        let current = preference.current(&context.settings);
                        let next = usize::from(options[0].1 == current);
                        let (_, value) = options.into_iter().nth(next).unwrap();
                        self.apply_value(preference, value, _hub, rq, context);
                    } else {
                        self.begin_input(preference, context);
                        self.choice = Some(preference);
                        self.return_page = self.page;
                        self.page = 0;
                        self.rebuild(rq, context);
                    }
                }
                true
            },
            Event::Select(EntryId::NumberKey(k)) => { self.key(k, _hub, rq, context); true },
            Event::Select(EntryId::SettingsApply(index)) => { self.choose(index, _hub, rq, context); true },
            Event::Back if self.action_group.is_some() => {
                self.action_group = None; self.page = self.choice_page; self.rebuild(rq, context); true
            },
            Event::Back if self.choice.is_some() => {
                self.choice = None; self.page = self.return_page; self.rebuild(rq, context); true
            },
            Event::Back if self.group.is_some() => {
                self.group = None; self.page = self.section_page; self.rebuild(rq, context); true
            },
            Event::Back if self.section.is_some() => { self.section = None; self.page = 0; self.rebuild(rq, context); true },
            Event::Reseed => { self.rebuild(rq, context); true },
            Event::Page(dir) => { self.turn(dir, rq, context); true },
            Event::Device(DeviceEvent::Button { code: ButtonCode::Forward, status: ButtonStatus::Pressed, .. }) |
            Event::Gesture(GestureEvent::Swipe { dir: Dir::West, .. }) => { self.turn(CycleDir::Next, rq, context); true },
            Event::Device(DeviceEvent::Button { code: ButtonCode::Backward, status: ButtonStatus::Pressed, .. }) |
            Event::Gesture(GestureEvent::Swipe { dir: Dir::East, .. }) => { self.turn(CycleDir::Previous, rq, context); true },
            Event::ToggleNear(ViewId::MainMenu, rect) => { toggle_main_menu(self, rect, None, rq, context); true },
            Event::ToggleNear(ViewId::BatteryMenu, rect) => { toggle_battery_menu(self, rect, None, rq, context); true },
            Event::ToggleNear(ViewId::ClockMenu, rect) => { toggle_clock_menu(self, rect, None, rq, context); true },
            _ => false,
        }
    }
    fn render(&self, fb: &mut dyn Framebuffer, rect: Rectangle, _fonts: &mut Fonts) { fb.draw_rectangle(&rect, WHITE); }
    fn resize(&mut self, rect: Rectangle, _hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        self.rect = rect; self.rebuild(rq, context);
    }
    fn is_background(&self) -> bool { true }
    fn rect(&self) -> &Rectangle { &self.rect }
    fn rect_mut(&mut self) -> &mut Rectangle { &mut self.rect }
    fn children(&self) -> &Vec<Box<dyn View>> { &self.children }
    fn children_mut(&mut self) -> &mut Vec<Box<dyn View>> { &mut self.children }
    fn id(&self) -> Id { self.id }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_every_reading_binding_and_action_available_once() {
        let mut bindings: Vec<_> = CONTROL_GROUPS.iter().flat_map(|(_, bindings)| bindings.iter().copied()).collect();
        bindings.sort_unstable();
        assert_eq!(bindings, Binding::ALL);

        let mut actions: Vec<_> = ACTION_GROUPS.iter().flat_map(|(_, actions)| actions.iter().copied()).collect();
        actions.extend([Action::Default, Action::Disabled]);
        actions.sort_unstable();
        assert_eq!(actions, Action::ALL);
    }
}
