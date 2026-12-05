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
                self.error.set(Some(format!(
                    "Could not save the keyboard layout: {reason}"
                )));
            }
        }
    }
}

struct Keyboard {
    layouts: Rc<Vec<KeyboardLayout>>,
    preference: LayoutPreference,
    layout_selection: SegmentedControlInteractionState,
    preview_scroll: ScrollState,
}

impl App for Keyboard {
    type Body = Box<dyn View>;

    fn new() -> Self {
        let layouts = parse_layouts(include_str!("../keyboard.layout")).expect("built-in layouts");
        let saved = preferred_layout();
        let selected = layouts
            .iter()
            .position(|layout| saved.as_deref() == Some(&format!("{BUILTIN}/{}", layout.name)))
            .unwrap_or(0);
        Self {
            layouts: Rc::new(layouts),
            preference: LayoutPreference::new(selected),
            layout_selection: SegmentedControlInteractionState::new(),
            preview_scroll: ScrollState::new(),
        }
    }

    fn window(&self) -> WindowOptions {
        let size = self.initial_size(&Theme::current());
        WindowOptions::new("Keyboard").size(size.width, size.height)
    }

    fn body(&self, _: &ViewContext) -> Self::Body {
        Box::new(self.scrollable_content(&Theme::current()))
    }
}

impl Keyboard {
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
        let titlebar = viewkit::decoration::metrics::TITLE_BAR_HEIGHT as f32;
        Size::new(width, (body_height + titlebar).ceil())
    }

    fn scrollable_content(&self, theme: &Theme) -> Scroll {
        Scroll::new(self.preview_scroll.clone()).content(self.content(theme))
    }

    fn content(&self, theme: &Theme) -> impl View + use<> {
        let mut content = VStack::new()
            .gap(StackGap::Medium)
            .alignment(StackAlignment::Stretch)
            .child(self.layout_picker())
            .child(LayoutPreview {
                layouts: self.layouts.clone(),
                selected: self.preference.applied.get(),
            });
        if let Some(error) = self.preference.error.get() {
            content = content.child(Text::caption(error));
        }
        Padding::all(theme.spacing.medium).content(content)
    }

    fn layout_picker(&self) -> SegmentedControl {
        let mut layouts = SegmentedControl::with_interaction(
            self.preference.choice.binding(),
            self.layout_selection.clone(),
        )
        .accessibility_label("Keyboard layout");
        for (index, layout) in self.layouts.iter().enumerate() {
            layouts = layouts.item(index, &layout.name);
        }
        let available = self.layouts.clone();
        let preference = self.preference.clone();
        layouts.on_change(move |index| {
            let key = format!("{BUILTIN}/{}", available[index].name);
            preference.apply(index, || save_preferred_layout(&key));
        })
    }
}

struct LayoutPreview {
    layouts: Rc<Vec<KeyboardLayout>>,
    selected: usize,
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
        keyboard.paint(
            &self.layouts,
            Rect::new(
                bounds.origin.x + (bounds.size.width - width) * 0.5,
                bounds.origin.y,
                width,
                bounds.size.height,
            ),
            layout.kana,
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
        let app = Keyboard {
            layouts: Rc::new(parse_layouts(include_str!("../keyboard.layout")).unwrap()),
            preference: LayoutPreference::new(1),
            layout_selection: SegmentedControlInteractionState::new(),
            preview_scroll: ScrollState::new(),
        };
        for width in [360., 700.] {
            let bounds = Rect::new(0., 0., width, 460.);
            let theme = Theme::current();
            let mut list = DisplayList::new();
            let mut text = TextMeasurer::new();
            let mut nodes = Vec::new();
            app.layout_picker().paint(
                bounds,
                &mut PaintContext::new(&mut list, &theme, &theme.typography, &mut text)
                    .with_viewport_bounds(bounds)
                    .with_accessibility_nodes(&mut nodes),
            );
            let radios = nodes
                .iter()
                .filter(|node| node.role == AccessibilityRole::RadioButton)
                .collect::<Vec<_>>();
            assert_eq!(radios.len(), 3);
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

    #[test]
    fn the_initial_height_fits_all_three_layouts_without_a_blank_footer() {
        use viewkit::typography::TextMeasurer;

        let app = Keyboard::new();
        let titlebar = viewkit::decoration::metrics::TITLE_BAR_HEIGHT as f32;
        for theme in [Theme::LIGHT, Theme::DARK] {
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
                assert!(content.height <= window.height - titlebar);
                tallest = tallest.max(content.height);
            }
            assert!(window.height - titlebar - tallest < 1.0);
            assert!(window.height < theme.layout.compact_window_height);
        }
    }

    #[test]
    fn a_short_viewport_scrolls_to_the_bottom_of_the_keyboard() {
        use viewkit::{draw_command::DisplayList, typography::TextMeasurer};

        let app = Keyboard::new();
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
        let space = nodes
            .iter()
            .find(|node| node.label.as_deref() == Some("Space"))
            .expect("the last row remains reachable");
        assert!(space.bounds.origin.y >= 0.0);
        assert!(space.bounds.origin.y + space.bounds.size.height <= viewport.size.height);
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
