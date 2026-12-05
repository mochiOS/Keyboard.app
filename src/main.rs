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
                self.error.set(Some(format!("Could not save the keyboard layout: {reason}")));
            }
        }
    }
}

struct Keyboard {
    layouts: Rc<Vec<KeyboardLayout>>,
    preference: LayoutPreference,
    layout_selection: SegmentedControlInteractionState,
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
        }
    }

    fn window(&self) -> WindowOptions {
        WindowOptions::new("Keyboard").compact()
    }

    fn body(&self, _: &ViewContext) -> Self::Body {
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
        Box::new(Padding::all(Theme::current().spacing.medium).content(content))
    }
}

impl Keyboard {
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
    fn measure(&self, constraints: Constraints, _: &mut MeasureContext<'_>) -> Size {
        let theme = Theme::current();
        let layout = &self.layouts[self.selected];
        let width = layout.preferred_width(constraints.maximum.width, &theme);
        constraints.constrain(Size::new(
            constraints.maximum.width,
            layout.preferred_height(width, &theme),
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
            accessibility::AccessibilityRole,
            draw_command::DisplayList,
            typography::TextMeasurer,
        };
        let app = Keyboard {
            layouts: Rc::new(parse_layouts(include_str!("../keyboard.layout")).unwrap()),
            preference: LayoutPreference::new(1),
            layout_selection: SegmentedControlInteractionState::new(),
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
            let radios = nodes.iter().filter(|node| node.role == AccessibilityRole::RadioButton).collect::<Vec<_>>();
            assert_eq!(radios.len(), 3);
            assert_eq!(radios.iter().filter(|node| node.checked == Some(true)).count(), 1);
            assert!(radios.iter().any(|node| node.label.as_deref() == Some("JIS") && node.selected));
            assert!(radios.iter().all(|node| node.focusable && node.bounds.size.width > 0.
                && node.bounds.origin.x + node.bounds.size.width <= width));
        }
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
