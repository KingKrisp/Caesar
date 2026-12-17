use super::button::Button;
use super::icon::Icon;
use super::input_field::InputField;
use super::keyboard::Keyboard;
use super::label::Label;
use super::presets_list::PresetsList;
use super::slider::Slider;
use super::{Align, Bus, EntryId, Event, Hub, Id, RenderData, RenderQueue, SliderId, View, ViewId, ID_FEEDER};
use super::{BORDER_RADIUS_MEDIUM, SMALL_BAR_HEIGHT, THICKNESS_LARGE};
use crate::device::CURRENT_DEVICE;
use crate::font::Fonts;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::{BorderSpec, CornerSpec, Rectangle};

use crate::color::{BLACK, WHITE};
use crate::context::Context;
use crate::frontlight::LightLevels;
use crate::gesture::GestureEvent;
use crate::settings::{guess_frontlight, LightPreset};
use crate::unit::scale_by_dpi;

struct Editor {
    index: Option<usize>,
    previous_keyboard: Rectangle,
    name: String,
}

pub struct FrontlightWindow {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    editor: Option<Editor>,
    page: usize,
}

impl FrontlightWindow {
    pub fn new(context: &mut Context) -> Self {
        let mut panel = Self {
            id: ID_FEEDER.next(),
            rect: Rectangle::default(),
            children: Vec::new(),
            editor: None,
            page: 0,
        };
        panel.layout(context);
        panel
    }

    fn layout(&mut self, context: &mut Context) {
        if let Some(list) = self.children.iter().find_map(|v| v.downcast_ref::<PresetsList>()) {
            self.page = list.page();
        }
        if let Some(editor) = &mut self.editor {
            if let Some(input) = self.children.iter().find_map(|v| v.downcast_ref::<InputField>()) {
                editor.name = input.value().to_owned();
            }
        }
        self.children.clear();
        let dpi = CURRENT_DEVICE.dpi;
        let (width, height) = context.display.dims;
        let row = scale_by_dpi(SMALL_BAR_HEIGHT, dpi) as i32;
        let inset = scale_by_dpi(42.0, dpi) as i32;
        let sliders = if CURRENT_DEVICE.has_natural_light() { 2 } else { 1 };
        let w = (width as i32 - 2 * inset).min(8 * row);
        let keyboard = self.editor.as_ref().map(|_| {
            let mut kb = rect![
                0,
                height as i32 - (4 * row).min(height as i32 * 2 / 5),
                width as i32,
                height as i32
            ];
            Keyboard::new(&mut kb, false, context)
        });
        let presets = &context.settings.frontlight_presets;
        let h = (sliders + 2 + i32::from(keyboard.is_some())) * row + inset / 2;
        let x = (width as i32 - w) / 2;
        let room = keyboard.as_ref().map_or(height as i32, |kb| kb.rect().min.y);
        let y = ((room - h) / 2).max(0);
        self.rect = rect![x, y, x + w, y + h];
        let left = x + inset;
        let right = x + w - inset;
        let bounds = |n: i32| rect![left, y + n * row, right, y + (n + 1) * row];
        let end = x + w - inset / 2;
        let slot = |i| rect![end - i * row, y + 8, end - (i - 1) * row, y + row];
        self.children.push(Box::new(
            Label::new(
                rect![left, y + 6, end - 3 * row, y + row],
                "Quick settings".into(),
                Align::Left(0),
            )
            .panel_title(),
        ));
        let bulb = if context.settings.frontlight {
            "bulb"
        } else {
            "bulb-off"
        };
        let mode = if context.fb.inverted() { "moon" } else { "frontlight" };
        self.children
            .push(Box::new(Icon::new(bulb, slot(3), Event::Toggle(ViewId::Frontlight))));
        self.children.push(Box::new(Icon::new(
            mode,
            slot(2),
            Event::Select(EntryId::ToggleInverted),
        )));
        self.children.push(Box::new(Icon::new(
            "close",
            slot(1),
            if self.editor.is_some() {
                Event::Back
            } else {
                Event::Close(ViewId::Frontlight)
            },
        )));
        let levels = if context.settings.frontlight {
            context.frontlight.levels()
        } else {
            context.settings.frontlight_levels
        };
        for (i, (name, id, value)) in [
            ("Brightness", SliderId::LightIntensity, levels.intensity),
            ("Warmth", SliderId::LightWarmth, levels.warmth),
        ]
        .into_iter()
        .take(sliders as usize)
        .enumerate()
        {
            let r = bounds(i as i32 + 1);
            let split = left + 2 * row;
            self.children.push(Box::new(Label::new(
                rect![left, r.min.y, split, r.max.y],
                name.into(),
                Align::Left(0),
            )));
            self.children.push(Box::new(Slider::new(
                rect![split, r.min.y, right, r.max.y],
                id,
                value,
                0.0,
                100.0,
            )));
        }
        let r = bounds(sliders + 1);
        let top = r.min.y + inset / 4 + 2;
        let bottom = r.max.y + inset / 4;
        if let (Some(editor), Some(keyboard)) = (&self.editor, keyboard) {
            let placeholder = if editor.index.is_some() {
                "Rename preset"
            } else {
                "Preset name"
            };
            self.children.push(Box::new(
                InputField::new(
                    rect![left, top + inset / 4, right, bottom - inset / 4],
                    ViewId::PresetName,
                )
                .placeholder(placeholder)
                .text(&editor.name, context)
                .focused(),
            ));
            let width = (w / 3 - inset).min(2 * row);
            let action = |x, event, label: &str| {
                Box::new(Button::new(
                    rect![x, bottom + inset / 4, x + width, bottom + row - inset / 3],
                    event,
                    label.into(),
                ))
            };
            self.children.push(action(left, Event::Back, "Cancel"));
            if let Some(index) = editor.index {
                self.children.push(action(
                    x + (w - width) / 2,
                    Event::Select(EntryId::RemovePreset(index)),
                    "Delete",
                ));
            }
            self.children
                .push(action(right - width, Event::Select(EntryId::SavePreset), "Save"));
            self.children.push(Box::new(keyboard));
            return;
        }
        let add = rect![end - row, top, end, bottom];
        let auto = presets.iter().skip(1).any(|p| {
            if presets[0].lightsensor_level.is_some() {
                p.lightsensor_level != presets[0].lightsensor_level
            } else {
                p.timestamp != presets[0].timestamp
            }
        });
        if presets.is_empty() {
            self.children.push(Box::new(Label::new(
                rect![left, top, add.min.x, bottom],
                "Presets".into(),
                Align::Left(0),
            )));
        } else {
            let mut start = left;
            if auto {
                self.children.push(Box::new(
                    Label::new(
                        rect![left, top, left + row + inset, bottom],
                        "Auto".into(),
                        Align::Center,
                    )
                    .event(Some(Event::Guess)),
                ));
                start += row + inset;
            }
            let mut list = PresetsList::new(rect![start, top, add.min.x, bottom]);
            list.update(presets, self.page);
            self.children.push(Box::new(list));
        }
        self.children.push(Box::new(Icon::new("add-preset", add, Event::Save)));
    }

    fn finish_edit(&mut self, name: Option<&str>, rq: &mut RenderQueue, context: &mut Context) {
        let Some(editor) = self.editor.take() else { return };
        context.kb_rect = editor.previous_keyboard;
        if let Some(name) = name {
            let label = name.trim().to_owned();
            if let Some(index) = editor.index {
                context.settings.frontlight_presets[index].label = label;
            } else {
                let lightsensor_level = if CURRENT_DEVICE.has_lightsensor() {
                    context.lightsensor.level().ok()
                } else {
                    None
                };
                let levels = if context.settings.frontlight {
                    context.frontlight.levels()
                } else {
                    context.settings.frontlight_levels
                };
                context.settings.frontlight_presets.push(LightPreset {
                    label,
                    lightsensor_level,
                    frontlight_levels: levels,
                    ..Default::default()
                });
                self.page = usize::MAX;
            }
        }
        self.refresh(rq, context);
    }

    pub fn refresh(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        let old = super::common::overlapping_rectangle(self);
        self.layout(context);
        if old != super::common::overlapping_rectangle(self) {
            rq.add(RenderData::expose(old, UpdateMode::Gui));
        }
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
        if let Some(kb) = self.children.iter().find(|v| v.is::<Keyboard>()) {
            rq.add(RenderData::new(kb.id(), *kb.rect(), UpdateMode::Gui));
        }
    }

    fn apply_levels(&mut self, levels: LightLevels, rq: &mut RenderQueue, context: &mut Context) {
        context.settings.frontlight_levels = levels;
        context.set_frontlight(true);
        self.refresh(rq, context);
    }
}

impl View for FrontlightWindow {
    fn handle_event(
        &mut self,
        evt: &Event,
        hub: &Hub,
        _bus: &mut Bus,
        rq: &mut RenderQueue,
        context: &mut Context,
    ) -> bool {
        match *evt {
            Event::Slider(id @ (SliderId::LightIntensity | SliderId::LightWarmth), value, _) => {
                // Preserve the other slider and the active drag when waking the light.
                let off = !context.settings.frontlight;
                if off {
                    context.set_frontlight(true);
                }
                if id == SliderId::LightIntensity {
                    context.frontlight.set_intensity(value);
                } else {
                    context.frontlight.set_warmth(value);
                }
                context.settings.frontlight_levels = context.frontlight.levels();
                if off {
                    if let Some(icon) = self.children.iter_mut().find_map(|v| v.downcast_mut::<Icon>()) {
                        icon.name = "bulb".into();
                        rq.add(RenderData::new(icon.id(), *icon.rect(), UpdateMode::Gui));
                    }
                }
            }
            Event::Toggle(ViewId::Frontlight) => {
                hub.send(Event::ToggleFrontlight).ok();
            }
            Event::ToggleFrontlight => {
                self.refresh(rq, context);
                return false;
            }
            Event::Select(EntryId::ToggleInverted) => {
                hub.send(Event::Select(EntryId::ToggleInverted)).ok();
            }
            Event::Save | Event::TogglePresetMenu(..) if self.editor.is_none() => {
                let index = if let Event::TogglePresetMenu(_, i) = *evt {
                    Some(i)
                } else {
                    None
                };
                let name = index
                    .map(|i| context.settings.frontlight_presets[i].label.clone())
                    .unwrap_or_default();
                self.editor = Some(Editor {
                    index,
                    name,
                    previous_keyboard: context.kb_rect,
                });
                self.refresh(rq, context);
            }
            Event::Back if self.editor.is_some() => self.finish_edit(None, rq, context),
            Event::Focus(_) | Event::Validate | Event::Show(ViewId::Keyboard) if self.editor.is_some() => (),
            Event::Select(EntryId::SavePreset) => {
                if let Some(name) = self
                    .children
                    .iter()
                    .find_map(|v| v.downcast_ref::<InputField>().map(|f| f.value().to_owned()))
                {
                    self.finish_edit(Some(&name), rq, context);
                }
            }
            Event::Submit(ViewId::PresetName, ref text) => self.finish_edit(Some(text), rq, context),
            Event::Gesture(GestureEvent::Tap(center)) if self.editor.is_some() => {
                if !self.rect.includes(center) && !context.kb_rect.includes(center) {
                    self.finish_edit(None, rq, context);
                }
            }
            Event::Gesture(GestureEvent::Tap(center)) if !self.rect.includes(center) => {
                hub.send(Event::Close(ViewId::Frontlight)).ok();
            }
            Event::Gesture(..) | Event::Device(crate::input::DeviceEvent::Finger { .. }) => (),
            Event::Select(EntryId::RemovePreset(index))
                if self.editor.as_ref().and_then(|e| e.index) == Some(index) =>
            {
                context.settings.frontlight_presets.remove(index);
                self.finish_edit(None, rq, context);
            }
            Event::LoadPreset(index) => {
                if let Some(preset) = context.settings.frontlight_presets.get(index) {
                    self.apply_levels(preset.frontlight_levels, rq, context);
                }
            }
            Event::Guess => {
                let sensor = if CURRENT_DEVICE.has_lightsensor() {
                    context.lightsensor.level().ok()
                } else {
                    None
                };
                if let Some(levels) = guess_frontlight(sensor, &context.settings.frontlight_presets) {
                    self.apply_levels(levels, rq, context);
                }
            }
            _ => return false,
        }
        true
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
        let dpi = CURRENT_DEVICE.dpi;

        let border_radius = scale_by_dpi(BORDER_RADIUS_MEDIUM, dpi) as i32;
        let border_thickness = scale_by_dpi(THICKNESS_LARGE, dpi) as u16;

        fb.draw_rounded_rectangle_with_border(
            &self.rect,
            &CornerSpec::Uniform(border_radius),
            &BorderSpec {
                thickness: border_thickness,
                color: BLACK,
            },
            &WHITE,
        );
        let row = scale_by_dpi(SMALL_BAR_HEIGHT, dpi) as i32;
        let inset = scale_by_dpi(42.0, dpi) as i32;
        let y = self.rect.max.y - (1 + i32::from(self.editor.is_some())) * row - inset / 4;
        fb.draw_rectangle(
            &rect![self.rect.min.x + inset, y, self.rect.max.x - inset, y + 2],
            crate::color::GRAY11,
        );
    }

    fn resize(&mut self, _rect: Rectangle, _hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        self.refresh(rq, context);
    }

    fn is_background(&self) -> bool {
        true
    }

    fn rect(&self) -> &Rectangle {
        &self.rect
    }

    fn rect_mut(&mut self) -> &mut Rectangle {
        &mut self.rect
    }

    fn children(&self) -> &Vec<Box<dyn View>> {
        &self.children
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn View>> {
        &mut self.children
    }

    fn id(&self) -> Id {
        self.id
    }
}
