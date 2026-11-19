use std::rc::Rc;
use viewkit::prelude::*;
use viewkit::software_keyboard::{
    KeyboardLayout, SoftwareKeyboard, parse_layouts, preferred_layout, save_preferred_layout,
};
use viewkit::view::{Constraints, MeasureContext, PaintContext};

const BUILTIN: &str = "org.mochios.keyboard";

struct Keyboard {
    layouts: Rc<Vec<KeyboardLayout>>,
    selected: State<usize>,
    error: State<Option<String>>,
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
            selected: State::new(selected),
            error: State::new(None),
        }
    }

    fn window(&self) -> WindowOptions {
        WindowOptions::new("Keyboard")
    }

    fn body(&self, _: &ViewContext) -> Self::Body {
        let mut controls = HStack::new().gap(StackGap::Small);
        for (index, layout) in self.layouts.iter().enumerate() {
            let key = format!("{BUILTIN}/{}", layout.name);
            let selected = self.selected.clone();
            let error = self.error.clone();
            let style = if selected.get() == index {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Standard
            };
            controls = controls.child(Button::new(&layout.name).style(style).on_click(move || {
                match save_preferred_layout(&key) {
                    Ok(()) => {
                        selected.set(index);
                        error.set(None);
                    }
                    Err(reason) => error.set(Some(format!(
                        "Could not save the keyboard layout: {reason}"
                    ))),
                }
            }));
        }
        let content = VStack::new()
            .gap(StackGap::Medium)
            .alignment(StackAlignment::Stretch)
            .child(controls)
            .child(LayoutPreview {
                layouts: self.layouts.clone(),
                selected: self.selected.get(),
            });
        if let Some(error) = self.error.get() {
            Box::new(Padding::all(16.0).content(content.child(Text::caption(error))))
        } else {
            Box::new(Padding::all(16.0).content(content))
        }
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
