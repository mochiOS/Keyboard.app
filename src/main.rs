use appcore::localization::Language;
use std::rc::Rc;
use viewkit::prelude::*;
use viewkit::software_keyboard::{
    KeyboardLayout, SoftwareKeyboard, parse_layouts, preferred_layout, save_preferred_layout,
};
use viewkit::view::{Constraints, MeasureContext, PaintContext};

const BUILTIN: &str = "org.mochios.keyboard";

#[derive(Clone)]
struct LayoutPreference {
    choice: State<usize>,
    applied: State<usize>,
    error: State<Option<String>>,
}

impl LayoutPreference {
    fn new(applied: usize) -> Self {
        Self {
            choice: State::new(applied),
            applied: State::new(applied),
            error: State::new(None),
        }
    }

    fn apply<E: std::fmt::Display>(&self, requested: usize, save: impl FnOnce() -> Result<(), E>) {
        match save() {
            Ok(()) => {
                self.applied.set(requested);
                self.error.set(None);
            }
            Err(reason) => {
                self.choice.set(self.applied.get());
                self.error.set(Some(reason.to_string()));
            }
        }
    }
}

struct Keyboard {
    language: Language,
    layouts: Rc<Vec<KeyboardLayout>>,
    preference: LayoutPreference,
    layout_selection: SegmentedControlInteractionState,
    preview_scroll: ScrollState,
}

impl App for Keyboard {
    type Body = Box<dyn View>;

    fn new() -> Self {
        Self::with_language(Language::current())
    }

    fn window(&self) -> WindowOptions {
        let size = self.initial_size(&Theme::current());
        WindowOptions::new(self.title()).size(size.width, size.height)
    }

    fn body(&self, _: &ViewContext) -> Self::Body {
        Box::new(self.scrollable_content(&Theme::current()))
    }
}

impl Keyboard {
    fn with_language(language: Language) -> Self {
        let layouts = parse_layouts(include_str!("../keyboard.layout")).expect("built-in layouts");
        let saved = preferred_layout();
        let selected = layouts
            .iter()
            .position(|layout| saved.as_deref() == Some(&format!("{BUILTIN}/{}", layout.name)))
            .unwrap_or(0);
        Self {
            language,
            layouts: Rc::new(layouts),
            preference: LayoutPreference::new(selected),
            layout_selection: SegmentedControlInteractionState::new(),
            preview_scroll: ScrollState::new(),
        }
    }

    fn title(&self) -> &'static str {
        self.language.text("Keyboard", "キーボード")
    }

    fn initial_size(&self, theme: &Theme) -> Size {
        let width = theme.layout.compact_window_width;
        let padding = 2.0 * theme.spacing.medium;
        let content_width = width - padding;
        let preview_height = self.layouts.iter().fold(0.0_f32, |height, layout| {
            height.max(layout.preferred_height(layout.preferred_width(content_width, theme), theme))
        });
        let selector_height =
            theme.layout.segmented_control_height + 2.0 * theme.layout.segmented_control_inset;
        let body_height =
            padding + selector_height + StackGap::Medium.resolve(&theme.spacing) + preview_height;
        // WindowOptions sizes the client surface. The desktop adds the title bar.
        Size::new(width, body_height.ceil())
    }

    fn scrollable_content(&self, theme: &Theme) -> Scroll {
        Scroll::new(self.preview_scroll.clone()).content(self.content(theme))
    }

    fn content(&self, theme: &Theme) -> impl View + use<> {
        let mut content = VStack::new()
            .gap(StackGap::Medium)
            .alignment(StackAlignment::Stretch)
            .child(self.layout_picker());
        if let Some(error) = self.preference.error.get() {
            let message = self.language.text(
                "Could not save the keyboard layout.",
                "キーボード配列を保存できませんでした。",
            );
            content = content
                .child(Text::body(format!("{message} {error}")).color(theme.colors.destructive));
        }
        content = content.child(LayoutPreview {
            layouts: self.layouts.clone(),
            selected: self.preference.applied.get(),
            language: self.language,
        });
        Padding::all(theme.spacing.medium).content(content)
    }

    fn layout_picker(&self) -> SegmentedControl {
        let mut layouts = SegmentedControl::with_interaction(
            self.preference.choice.binding(),
            self.layout_selection.clone(),
        )
        .accessibility_label(self.language.text("Keyboard layout", "キーボード配列"));
        for (index, layout) in self.layouts.iter().enumerate() {
            layouts = layouts.item(index, layout_label(layout, self.language));
        }
        let available = self.layouts.clone();
        let preference = self.preference.clone();
        layouts.on_change(move |index| {
            let key = format!("{BUILTIN}/{}", available[index].name);
            preference.apply(index, || save_preferred_layout(&key));
        })
    }
}

fn layout_label(layout: &KeyboardLayout, language: Language) -> &str {
    match layout.name.as_str() {
        "かな" => language.text("Kana", "かな"),
        name => name,
    }
}

struct LayoutPreview {
    layouts: Rc<Vec<KeyboardLayout>>,
    selected: usize,
    language: Language,
}

impl View for LayoutPreview {
    fn measure(&self, constraints: Constraints, context: &mut MeasureContext<'_>) -> Size {
        let theme = context.theme;
        let layout = &self.layouts[self.selected];
        let width = layout.preferred_width(constraints.maximum.width, theme);
        constraints.constrain(Size::new(
            constraints.maximum.width,
            layout.preferred_height(width, theme),
        ))
    }

    fn paint(&self, bounds: Rect, context: &mut PaintContext<'_>) {
        let mut keyboard = SoftwareKeyboard::default();
        keyboard.selected = self.selected;
        let layout = &self.layouts[self.selected];
        let width = layout.preferred_width(bounds.size.width, context.theme);
        let label = format!(
            "{}: {}",
            self.language
                .text("Keyboard layout preview", "キーボード配列のプレビュー"),
            layout_label(layout, self.language),
        );
        keyboard.paint_preview(
            &self.layouts,
            Rect::new(
                bounds.origin.x + (bounds.size.width - width) * 0.5,
                bounds.origin.y,
                width,
                bounds.size.height,
            ),
            layout.kana,
            &label,
            context,
        );
    }
}

fn main() -> Result<(), ViewKitError> {
    run::<Keyboard>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_failure_restores_the_applied_layout_and_preserves_the_preview() {
        let preference = LayoutPreference::new(0);
        preference.choice.set(1);
        preference.apply(1, || Ok::<(), &str>(()));
        assert_eq!(preference.applied.get(), 1);
        assert_eq!(preference.choice.get(), 1);

        preference.choice.set(2);
        preference.apply(2, || Err("read-only"));
        assert_eq!(preference.applied.get(), 1);
        assert_eq!(preference.choice.get(), 1);
        assert!(preference.error.get().unwrap().contains("read-only"));
    }

    #[test]
    fn the_layout_picker_exposes_one_checked_option_at_narrow_and_normal_widths() {
        use viewkit::{
            accessibility::AccessibilityRole, draw_command::DisplayList, typography::TextMeasurer,
        };
        for (language, theme, window_title, group_label, kana) in [
            (
                Language::English,
                Theme::MATERIAL_LIGHT,
                "Keyboard",
                "Keyboard layout",
                "Kana",
            ),
            (
                Language::Japanese,
                Theme::MATERIAL_DARK,
                "キーボード",
                "キーボード配列",
                "かな",
            ),
        ] {
            let app = Keyboard::with_language(language);
            app.preference.choice.set(1);
            assert_eq!(app.title(), window_title);
            for width in [360., 700.] {
                let bounds = Rect::new(0., 0., width, 460.);
                let mut list = DisplayList::new();
                let mut text = TextMeasurer::new();
                let mut nodes = Vec::new();
                app.layout_picker().paint(
                    bounds,
                    &mut PaintContext::new(&mut list, &theme, &theme.typography, &mut text)
                        .with_viewport_bounds(bounds)
                        .with_accessibility_nodes(&mut nodes),
                );
                assert!(nodes.iter().any(|node| {
                    node.role == AccessibilityRole::RadioGroup
                        && node.label.as_deref() == Some(group_label)
                }));
                let radios = nodes
                    .iter()
                    .filter(|node| node.role == AccessibilityRole::RadioButton)
                    .collect::<Vec<_>>();
                assert_eq!(radios.len(), 3);
                assert!(
                    radios
                        .iter()
                        .any(|node| node.label.as_deref() == Some(kana))
                );
                assert_eq!(
                    radios
                        .iter()
                        .filter(|node| node.checked == Some(true))
                        .count(),
                    1
                );
                assert!(
                    radios
                        .iter()
                        .any(|node| node.label.as_deref() == Some("JIS") && node.selected)
                );
                assert!(radios.iter().all(|node| node.focusable
                    && node.bounds.size.width > 0.
                    && node.bounds.origin.x + node.bounds.size.width <= width));
            }
        }
    }

    #[test]
    fn the_save_error_is_visible_without_scrolling_past_the_preview() {
        use viewkit::{
            accessibility::AccessibilityRole, draw_command::DisplayList, typography::TextMeasurer,
        };

        for (language, theme, message) in [
            (
                Language::English,
                Theme::MATERIAL_LIGHT,
                "Could not save the keyboard layout.",
            ),
            (
                Language::Japanese,
                Theme::MATERIAL_DARK,
                "キーボード配列を保存できませんでした。",
            ),
        ] {
            let mut app = Keyboard::with_language(language);
            app.preference = LayoutPreference::new(2);
            app.preference.choice.set(1);
            app.preference.apply(1, || Err("read-only"));
            let viewport = Rect::new(0., 0., 360., 160.);
            let mut display = DisplayList::new();
            let mut text = TextMeasurer::new();
            let mut nodes = Vec::new();
            app.scrollable_content(&theme).paint(
                viewport,
                &mut PaintContext::new(&mut display, &theme, &theme.typography, &mut text)
                    .with_viewport_bounds(viewport)
                    .with_accessibility_nodes(&mut nodes),
            );
            let picker = nodes
                .iter()
                .find(|node| node.role == AccessibilityRole::RadioGroup)
                .expect("the selector remains on screen");
            let status = nodes
                .iter()
                .find(|node| {
                    node.label.as_deref().is_some_and(|label| {
                        label.starts_with(message) && label.ends_with("read-only")
                    })
                })
                .expect("save error is visible below the layout selector");
            assert!(status.bounds.origin.y >= picker.bounds.origin.y + picker.bounds.size.height);
            assert!(
                status.bounds.origin.y + status.bounds.size.height <= viewport.size.height,
                "save error is visible below the layout selector: {:?}",
                status.bounds
            );
            assert_eq!(app.preview_scroll.offset_y(), 0.0);
            assert_eq!(app.preference.applied.get(), 2);
            assert_eq!(app.preference.choice.get(), 2);
        }
    }

    #[test]
    fn the_initial_client_height_matches_the_tallest_layout() {
        use viewkit::typography::TextMeasurer;

        let app = Keyboard::new();
        for theme in [Theme::MATERIAL_LIGHT, Theme::MATERIAL_DARK] {
            let window = app.initial_size(&theme);
            let mut text_measurer = TextMeasurer::new();
            let mut context = MeasureContext {
                theme: &theme,
                typography: &theme.typography,
                text_measurer: &mut text_measurer,
            };
            let mut tallest = 0.0_f32;
            for selected in 0..app.layouts.len() {
                app.preference.applied.set(selected);
                let content = app.content(&theme).measure(
                    Constraints::loose(Size::new(window.width, f32::INFINITY)),
                    &mut context,
                );
                assert!(content.height <= window.height);
                tallest = tallest.max(content.height);
            }
            assert_eq!(window.height, tallest.ceil());
            assert!(window.height < theme.layout.compact_window_height);
        }
    }

    #[test]
    fn a_short_viewport_scrolls_to_the_bottom_of_the_keyboard() {
        use viewkit::{
            accessibility::AccessibilityRole, draw_command::DisplayList, typography::TextMeasurer,
        };

        let app = Keyboard::with_language(Language::English);
        app.preference.applied.set(0);
        let theme = Theme::DARK;
        let viewport = Rect::new(0.0, 0.0, 540.0, 160.0);
        let scroll = app.scrollable_content(&theme);
        let mut list = DisplayList::new();
        let mut text = TextMeasurer::new();
        let mut nodes = Vec::new();
        app.preview_scroll.set_offset(0.0, f32::MAX);
        scroll.paint(
            viewport,
            &mut PaintContext::new(&mut list, &theme, &theme.typography, &mut text)
                .with_viewport_bounds(viewport)
                .with_accessibility_nodes(&mut nodes),
        );
        assert!(app.preview_scroll.offset_y() > 0.0);
        let preview = nodes
            .iter()
            .find(|node| node.label.as_deref() == Some("Keyboard layout preview: US"))
            .expect("the keyboard preview remains available after scrolling");
        assert_eq!(preview.role, AccessibilityRole::Image);
        assert!(!preview.focusable);
        assert!(
            !nodes
                .iter()
                .any(|node| node.role == AccessibilityRole::Button)
        );
        assert!(list.commands().iter().any(|command| matches!(
            command,
            viewkit::draw_command::DrawCommand::DrawText { command } if command.text == "Space"
        )));
    }

    #[test]
    fn the_bundle_provides_us_jis_and_flick() {
        let layouts = parse_layouts(include_str!("../keyboard.layout")).unwrap();
        assert_eq!(
            layouts
                .iter()
                .map(|layout| layout.name.as_str())
                .collect::<Vec<_>>(),
            ["US", "JIS", "かな"]
        );
        assert!(!layouts[0].kana && !layouts[1].kana && layouts[2].kana);
    }
}
