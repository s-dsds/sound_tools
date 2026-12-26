//! The per-frame UI context: interaction and the standard widgets.

use crate::geom::{Pos, Rect};
use crate::input::{Input, Key, KeySet};
use crate::keyboard::Shortcut;
use crate::paint::{Align, Color, Painter, Text};
use crate::theme::Theme;
use baseview::MouseCursor;

/// State that lives across frames.
pub(crate) struct UiState {
    /// Widget that owns the pressed mouse button.
    active: Option<u64>,
    press_pos: Pos,
    menu: Option<Menu>,
    menu_choice: Option<(u64, usize)>,
    /// The row picked in a menu opened with [`Ui::open_menu_tree`], as its path.
    tree_choice: Option<(u64, Vec<usize>)>,
    /// Text field with keyboard focus.
    focus: Option<u64>,
    /// The frame in which that field was last drawn, or was given the keyboard.
    focus_seen: u64,
    scroll: Vec<(u64, f32)>,
    frame: u64,
    pub(crate) cursor: MouseCursor,
    pub(crate) redraw: bool,
    /// Some drop target already took this frame's dropped files.
    drop_taken: bool,
    /// What [`Ui::own_keys`] and [`Ui::own_shortcuts`] were asked for in this frame.
    pub(crate) own_keys: KeySet,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            active: None,
            press_pos: Pos::default(),
            menu: None,
            menu_choice: None,
            tree_choice: None,
            focus: None,
            focus_seen: 0,
            scroll: Vec::new(),
            frame: 0,
            cursor: MouseCursor::Default,
            redraw: false,
            drop_taken: false,
            own_keys: KeySet::default(),
        }
    }
}

/// Owns the button after [`Ui::cancel_drag`]: no widget has this id.
const NOBODY: u64 = 0;

impl UiState {
    fn give_focus(&mut self, id: u64) {
        self.focus = Some(id);
        self.focus_seen = self.frame;
        self.redraw = true;
    }

    /// Lets go of what no widget is there to let go of any more: every widget has had its turn
    /// in this frame. `down`: the button is held.
    fn tidy(&mut self, down: bool) {
        if !down {
            self.active = None;
        }
        if self.focus.is_some() && self.focus_seen != self.frame {
            // A field may appear in the frame after it was given the keyboard.
            if self.focus_seen + 1 < self.frame {
                self.focus = None;
            }
            self.redraw = true;
        }
    }

    pub(crate) fn wants_keyboard(&self) -> bool {
        self.focus.is_some() || self.menu.is_some()
    }
}

struct Menu {
    owner: u64,
    rect: Rect,
    items: Vec<String>,
    selected: Option<usize>,
    opened_frame: u64,
    /// The rows of a menu opened with [`Ui::open_menu_tree`]; empty for a plain menu.
    tree: Vec<MenuItem>,
    /// The rows whose submenus are open, one per level.
    open: Vec<usize>,
}

/// One row of a menu opened with [`Ui::open_menu_tree`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    pub label: String,
    /// A small colour chip drawn before the label.
    pub swatch: Option<Color>,
    /// Drawn dim; it cannot be picked.
    pub disabled: bool,
    /// The rows of the submenu this row opens beside it when the pointer rests on it. A row with
    /// children is never picked itself.
    pub children: Vec<MenuItem>,
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), ..Self::default() }
    }

    /// A row that opens `children` as a submenu.
    pub fn submenu(label: impl Into<String>, children: Vec<MenuItem>) -> Self {
        Self { label: label.into(), children, ..Self::default() }
    }

    pub fn with_swatch(mut self, color: Color) -> Self {
        self.swatch = Some(color);
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The rows of the submenu reached by `path` (the rows opened, level by level).
fn tree_level<'m>(tree: &'m [MenuItem], path: &[usize]) -> &'m [MenuItem] {
    let mut items = tree;
    for &i in path {
        items = items.get(i).map_or(&[], |item| item.children.as_slice());
    }
    items
}

/// The row of a menu level under `y`, if any.
fn tree_row(level: Rect, rows: usize, y: f32) -> Option<usize> {
    let at = ((y - level.y - 4.0) / MENU_ROW).floor();
    (at >= 0.0 && (at as usize) < rows).then_some(at as usize)
}

/// What files dragged onto a region did this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropState {
    /// Files are being dragged over the region right now.
    pub hovered: bool,
    /// Files released in the region this frame; empty most of the time.
    pub files: Vec<std::path::PathBuf>,
}

fn claim_drop(input: &Input, taken: &mut bool, rect: Rect) -> DropState {
    let hovered = input.drag.is_some_and(|p| rect.contains(p));
    let files = if !*taken && !input.dropped.is_empty() && rect.contains(input.drop_pos) {
        *taken = true;
        input.dropped.clone()
    } else {
        Vec::new()
    };
    DropState { hovered, files }
}

/// What the pointer did to a region this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Interaction {
    pub hovered: bool,
    /// The left button went down on it this frame.
    pub pressed: bool,
    /// It owns the held left button (dragging).
    pub held: bool,
    /// The button it owned was released this frame.
    pub released: bool,
    /// Pressed and released on it.
    pub clicked: bool,
    /// `pressed` was the second press of a double click.
    pub double: bool,
    /// Right button went down on it this frame.
    pub right_pressed: bool,
    /// Pointer movement this frame while held.
    pub delta: Pos,
    /// Pointer offset from where the press started.
    pub from_press: Pos,
}

/// Result of a continuous control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slide {
    /// New value (0..=1) if the user changed it this frame.
    pub value: Option<f64>,
    /// The user grabbed the control this frame.
    pub began: bool,
    /// The user let go of the control this frame.
    pub ended: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct KnobStyle<'a> {
    pub label: &'a str,
    /// Formatted current value, shown under the knob.
    pub value_text: &'a str,
    /// Draw the value arc from the centre instead of from the minimum.
    pub bipolar: bool,
    pub color: Color,
}

pub struct Ui<'a> {
    pub p: Painter<'a>,
    pub input: &'a Input,
    pub theme: &'a Theme,
    /// The whole window, in logical pixels.
    pub bounds: Rect,
    st: &'a mut UiState,
}

const MENU_ROW: f32 = 26.0;

impl<'a> Ui<'a> {
    pub(crate) fn new(p: Painter<'a>, input: &'a Input, theme: &'a Theme, bounds: Rect, st: &'a mut UiState) -> Self {
        st.frame += 1;
        st.cursor = MouseCursor::Default;
        st.redraw = false;
        st.drop_taken = false;
        st.own_keys = KeySet::default();
        Self { p, input, theme, bounds, st }
    }

    /// Stable id for a widget from a name.
    pub fn id(name: &str) -> u64 {
        // FNV-1a
        name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }

    /// Derives the id of item `index` of a repeated widget.
    pub fn id_n(base: u64, index: usize) -> u64 {
        (base ^ (index as u64).wrapping_add(0x9e37_79b9_7f4a_7c15)).wrapping_mul(0x0100_0000_01b3)
    }

    /// Asks for another frame right after this one (animations).
    pub fn request_redraw(&mut self) {
        self.st.redraw = true;
    }

    /// Keys that a page on top uses, such as Escape to close it. To be asked for in every frame the page
    /// is open; a [`Key::Char`] is not to be had.
    ///
    /// A window inside a host leaves the keys to the host while no text field and no menu is open. These
    /// come to us all the same, with or without Shift, as long as the pointer is over the window. The host
    /// does not get them then, but it keeps all others, the space bar above all.
    pub fn own_keys(&mut self, keys: &'static [Key]) {
        keys.iter().for_each(|key| self.st.own_keys.add(*key));
    }

    /// The same for Ctrl and a letter, such as Ctrl+C on a page where something can be copied. What the
    /// whole app needs all the time it asks for with [`App::own_keys`](crate::App::own_keys).
    pub fn own_shortcuts(&mut self, shortcuts: &'static [Shortcut]) {
        shortcuts.iter().for_each(|shortcut| self.st.own_keys.add_shortcut(*shortcut));
    }

    pub fn set_cursor(&mut self, cursor: MouseCursor) {
        self.st.cursor = cursor;
    }

    /// Files dragged onto `rect` and dropped in it, for this frame. When targets overlap, call
    /// this for the top one first: it takes the dropped files, so the others see none.
    pub fn drop_target(&mut self, rect: Rect) -> DropState {
        claim_drop(self.input, &mut self.st.drop_taken, rect)
    }

    /// A widget is being dragged.
    pub fn is_dragging(&self) -> bool {
        self.st.active.is_some()
    }

    fn pointer_free(&self) -> bool {
        self.st.menu.is_none() && self.input.mouse_in
    }

    /// Pointer is over `rect` and not captured by a menu or another widget's drag.
    pub fn hovers(&self, rect: Rect) -> bool {
        self.pointer_free() && self.st.active.is_none() && rect.contains(self.input.mouse)
    }

    /// Tracks the pointer over `rect`. When regions overlap, call this for the top one first:
    /// whoever sees the press first owns it until release.
    pub fn interact(&mut self, id: u64, rect: Rect) -> Interaction {
        let input = self.input;
        let inside = self.pointer_free() && rect.contains(input.mouse);
        let mut out = Interaction { hovered: inside && self.st.active.is_none_or(|a| a == id), ..Default::default() };
        if inside && self.st.active.is_none() {
            if input.pressed {
                self.st.active = Some(id);
                self.st.press_pos = input.mouse;
                out.pressed = true;
                out.double = input.double;
            }
            out.right_pressed = input.right_pressed;
        }
        if self.st.active == Some(id) {
            out.held = true;
            out.delta = if out.pressed { Pos::default() } else { input.mouse_delta };
            out.from_press = input.mouse - self.st.press_pos;
            if input.released || !input.down {
                self.st.active = None;
                out.held = false;
                out.released = true;
                out.clicked = rect.contains(input.mouse) && !input.let_go;
            }
        }
        out
    }

    // ---- basic drawing helpers ----------------------------------------------------------------

    pub fn text_style(&self) -> Text {
        Text::new(self.theme.font, self.theme.text)
    }

    pub fn dim_style(&self) -> Text {
        Text::new(self.theme.font_small, self.theme.text_dim)
    }

    /// A raised surface.
    pub fn panel(&mut self, rect: Rect) {
        self.p.rrect(rect, self.theme.radius + 2.0, self.theme.panel);
        self.p.rrect_stroke(rect, self.theme.radius + 2.0, 1.0, self.theme.border.alpha(0.6));
    }

    /// A recessed surface for editors.
    pub fn well(&mut self, rect: Rect) {
        self.p.rrect(rect, self.theme.radius, self.theme.well);
        self.p.rrect_stroke(rect, self.theme.radius, 1.0, self.theme.border.alpha(0.5));
    }

    /// Small uppercase-style section caption.
    pub fn caption(&mut self, rect: Rect, text: &str) {
        let style = Text::new(self.theme.font_small, self.theme.text_faint).bold();
        self.p.text_in(rect, text, style);
    }

    // ---- widgets ------------------------------------------------------------------------------

    pub fn button(&mut self, id: u64, rect: Rect, label: &str) -> bool {
        self.button_ex(id, rect, label, false, self.theme.accent)
    }

    /// A button that can look selected (tabs, toggles, list rows). Returns true when clicked.
    pub fn button_ex(&mut self, id: u64, rect: Rect, label: &str, selected: bool, accent: Color) -> bool {
        let it = self.interact(id, rect);
        let t = self.theme;
        let fill = if selected {
            accent.mix(t.panel, if it.held { 0.35 } else if it.hovered { 0.1 } else { 0.2 })
        } else if it.held {
            t.control_hover.mix(t.text, 0.08)
        } else if it.hovered {
            t.control_hover
        } else {
            t.control
        };
        self.p.rrect(rect, t.radius, fill);
        let color = if selected { Color::hex(0x14161b) } else { t.text };
        let mut style = Text::new(t.font, color).align(Align::Center);
        style.bold = selected;
        self.p.text_in(rect.inset_xy(6.0, 0.0), label, style);
        if it.hovered {
            self.set_cursor(MouseCursor::Hand);
        }
        it.clicked
    }

    /// A switch. Returns true when clicked (the caller flips the value).
    pub fn toggle(&mut self, id: u64, rect: Rect, label: &str, on: bool, accent: Color) -> bool {
        let it = self.interact(id, rect);
        let t = self.theme;
        let track = Rect::new(rect.x, rect.y + (rect.h - 18.0) * 0.5, 32.0, 18.0);
        let fill = if on { accent } else if it.hovered { t.control_hover } else { t.control };
        self.p.rrect(track, 9.0, fill);
        let knob_x = if on { track.right() - 9.0 } else { track.x + 9.0 };
        self.p.circle(Pos::new(knob_x, track.y + 9.0), 6.5, if on { Color::hex(0x14161b) } else { t.text_dim });
        let label_rect = Rect::new(track.right() + 8.0, rect.y, (rect.w - 40.0).max(0.0), rect.h);
        self.p.text_in(label_rect, label, Text::new(t.font, if on { t.text } else { t.text_dim }));
        if it.hovered {
            self.set_cursor(MouseCursor::Hand);
        }
        it.clicked
    }

    /// A "−", value, "+" row of `text` between two buttons. Returns the direction clicked: -1, 0
    /// or 1.
    pub fn stepper(&mut self, id: u64, rect: Rect, text: &str) -> i32 {
        const STEP_W: f32 = 32.0;
        let mut rect = rect;
        let mut dir = 0;
        if self.button(Self::id_n(id, 0), rect.take_left(STEP_W), "\u{2212}") {
            dir = -1;
        }
        if self.button(Self::id_n(id, 1), rect.take_right(STEP_W), "+") {
            dir = 1;
        }
        let style = Text::new(self.theme.font, self.theme.text).align(Align::Center);
        self.p.text_in(rect, text, style);
        dir
    }

    /// A rotary control over 0..=1. Drag vertically (Shift for fine), wheel to nudge,
    /// double-click to reset to `default`.
    pub fn knob(&mut self, id: u64, rect: Rect, value: f64, default: f64, style: KnobStyle) -> Slide {
        let it = self.interact(id, rect);
        let input = self.input;
        let mut out = Slide { began: it.pressed, ended: it.released, ..Default::default() };
        let mut v = value.clamp(0.0, 1.0);
        if it.pressed && it.double {
            v = default;
            out.value = Some(v);
        } else if it.held && it.delta.y != 0.0 {
            let per_px = if input.shift { 1.0 / 2000.0 } else { 1.0 / 200.0 };
            v = (v - f64::from(it.delta.y) * per_px).clamp(0.0, 1.0);
            out.value = Some(v);
        } else if it.hovered && !it.held && input.wheel.y != 0.0 {
            let step = if input.shift { 0.002 } else { 0.02 };
            v = (v + f64::from(input.wheel.y) * step).clamp(0.0, 1.0);
            out = Slide { value: Some(v), began: true, ended: true };
        }
        if it.hovered || it.held {
            self.set_cursor(MouseCursor::NsResize);
        }

        let t = self.theme;
        let label_h = 14.0;
        let label = Rect::new(rect.x, rect.y, rect.w, label_h);
        let value_rect = Rect::new(rect.x, rect.bottom() - label_h, rect.w, label_h);
        let dial = Rect::new(rect.x, rect.y + label_h, rect.w, rect.h - 2.0 * label_h);
        let c = dial.center();
        let r = (dial.w.min(dial.h) * 0.5 - 3.0).max(4.0);
        let (a0, a1) = (0.75 * std::f32::consts::PI, 2.25 * std::f32::consts::PI);
        let angle = a0 + (a1 - a0) * v as f32;
        let active = it.hovered || it.held;

        self.p.arc(c, r, a0, a1, 3.0, t.control);
        let from = if style.bipolar { (a0 + a1) * 0.5 } else { a0 };
        self.p.arc(c, r, from, angle, 3.0, style.color);
        self.p.circle(c, r - 5.0, if active { t.control_hover } else { t.control });
        let tip = Pos::new(c.x + angle.cos() * (r - 7.0), c.y + angle.sin() * (r - 7.0));
        let base = Pos::new(c.x + angle.cos() * (r - 13.0).max(1.0), c.y + angle.sin() * (r - 13.0).max(1.0));
        self.p.line(base, tip, 2.0, if active { t.text } else { t.text_dim });

        self.p.text_in(label, style.label, Text::new(t.font_small, t.text_dim).align(Align::Center));
        let value_color = if active { t.text } else { t.text_dim };
        self.p.text_in(value_rect, style.value_text, Text::new(t.font_small, value_color).align(Align::Center));
        out
    }

    /// A horizontal slider over 0..=1 with the same gestures as [`Ui::knob`].
    pub fn slider(&mut self, id: u64, rect: Rect, value: f64, default: f64, color: Color) -> Slide {
        let it = self.interact(id, rect);
        let mut out = Slide { began: it.pressed, ended: it.released, ..Default::default() };
        let mut v = value.clamp(0.0, 1.0);
        let track = Rect::new(rect.x + 6.0, rect.y + rect.h * 0.5 - 2.0, (rect.w - 12.0).max(1.0), 4.0);
        if it.pressed && it.double {
            v = default;
            out.value = Some(v);
        } else if it.held && (it.pressed || it.delta.x != 0.0) {
            v = f64::from(((self.input.mouse.x - track.x) / track.w).clamp(0.0, 1.0));
            out.value = Some(v);
        }
        if it.hovered || it.held {
            self.set_cursor(MouseCursor::EwResize);
        }
        let t = self.theme;
        self.p.rrect(track, 2.0, t.control);
        self.p.rrect(Rect::new(track.x, track.y, track.w * v as f32, track.h), 2.0, color);
        let handle = Pos::new(track.x + track.w * v as f32, track.y + 2.0);
        self.p.circle(handle, 6.0, if it.hovered || it.held { t.text } else { t.text_dim });
        out
    }

    /// Opens a pop-up menu owned by `owner`, below (or above) `anchor`.
    pub fn open_menu(&mut self, owner: u64, anchor: Rect, items: Vec<String>, selected: Option<usize>) {
        let width = items
            .iter()
            .map(|s| self.p.text_width(s, self.text_style()))
            .fold(anchor.w, f32::max)
            + 28.0;
        let height = items.len() as f32 * MENU_ROW + 8.0;
        let mut rect = Rect::new(anchor.x, anchor.bottom() + 4.0, width, height);
        if rect.bottom() > self.bounds.bottom() - 4.0 {
            rect.y = (anchor.y - height - 4.0).max(self.bounds.y + 4.0);
        }
        rect.x = rect.x.min(self.bounds.right() - width - 4.0).max(self.bounds.x + 4.0);
        self.st.menu = Some(Menu { owner, rect, items, selected, opened_frame: self.st.frame, tree: Vec::new(), open: Vec::new() });
        self.st.redraw = true;
    }

    /// Size of a menu level holding `items`, at least `min_w` wide.
    fn tree_size(&self, items: &[MenuItem], min_w: f32) -> (f32, f32) {
        let style = self.text_style();
        let width = items
            .iter()
            .map(|item| {
                let chip = if item.swatch.is_some() { 20.0 } else { 0.0 };
                let arrow = if item.children.is_empty() { 0.0 } else { 18.0 };
                self.p.text_width(&item.label, style) + chip + arrow
            })
            .fold(min_w, f32::max)
            + 28.0;
        (width, items.len() as f32 * MENU_ROW + 8.0)
    }

    /// Opens a pop-up menu owned by `owner` below (or above) `anchor`, whose rows may open
    /// submenus of their own. Read the choice with [`Ui::menu_tree_result`].
    pub fn open_menu_tree(&mut self, owner: u64, anchor: Rect, items: Vec<MenuItem>) {
        let (width, height) = self.tree_size(&items, anchor.w);
        let mut rect = Rect::new(anchor.x, anchor.bottom() + 4.0, width, height);
        if rect.bottom() > self.bounds.bottom() - 4.0 {
            rect.y = (anchor.y - height - 4.0).max(self.bounds.y + 4.0);
        }
        rect.x = rect.x.min(self.bounds.right() - width - 4.0).max(self.bounds.x + 4.0);
        self.st.menu =
            Some(Menu { owner, rect, items: Vec::new(), selected: None, opened_frame: self.st.frame, tree: items, open: Vec::new() });
        self.st.redraw = true;
    }

    /// The row picked from the menu `owner` opened with [`Ui::open_menu_tree`], once: its index
    /// in each level, from the top level down.
    pub fn menu_tree_result(&mut self, owner: u64) -> Option<Vec<usize>> {
        match self.st.tree_choice.take() {
            Some((o, path)) if o == owner => Some(path),
            other => {
                self.st.tree_choice = other;
                None
            }
        }
    }

    /// Whether a pop-up menu is open.
    pub fn menu_is_open(&self) -> bool {
        self.st.menu.is_some()
    }

    /// Takes whatever is being dragged out of the hand, and closes the open menu: what they were
    /// for is gone. Until the button is up again nothing reacts to it.
    pub fn cancel_drag(&mut self) {
        if self.st.active.is_some() {
            self.st.active = Some(NOBODY);
        }
        self.st.menu = None;
    }

    /// Gives the keyboard to the text field `id`, as if it had been clicked.
    pub fn set_focus(&mut self, id: u64) {
        self.st.give_focus(id);
    }

    /// Whether a text field has the keyboard.
    pub fn editing_text(&self) -> bool {
        self.st.focus.is_some()
    }

    /// Whether the text field `id` has it.
    pub fn is_editing(&self, id: u64) -> bool {
        self.st.focus == Some(id)
    }

    /// The item picked from the menu `owner` opened, once.
    pub fn menu_result(&mut self, owner: u64) -> Option<usize> {
        match self.st.menu_choice {
            Some((o, index)) if o == owner => {
                self.st.menu_choice = None;
                Some(index)
            }
            _ => None,
        }
    }

    /// A button showing the current choice that opens a menu of `items`.
    pub fn dropdown(&mut self, id: u64, rect: Rect, items: &[&str], selected: usize) -> Option<usize> {
        let it = self.interact(id, rect);
        let t = self.theme;
        self.p.rrect(rect, t.radius, if it.hovered || it.held { t.control_hover } else { t.control });
        let label = items.get(selected).copied().unwrap_or("");
        self.p.text_in(Rect::new(rect.x + 10.0, rect.y, rect.w - 30.0, rect.h), label, self.text_style());
        let c = Pos::new(rect.right() - 14.0, rect.y + rect.h * 0.5);
        self.p.polyline(&[Pos::new(c.x - 4.0, c.y - 2.0), Pos::new(c.x, c.y + 2.0), Pos::new(c.x + 4.0, c.y - 2.0)], 1.5, t.text_dim);
        if it.hovered {
            self.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            self.open_menu(id, rect, items.iter().map(|s| (*s).to_owned()).collect(), Some(selected));
        }
        self.menu_result(id)
    }

    /// A single-line text box editing `text` in place. Returns true when the edit is committed
    /// (Enter, or focus moved away).
    pub fn text_field(&mut self, id: u64, rect: Rect, text: &mut String, max_len: usize) -> bool {
        let it = self.interact(id, rect);
        let input = self.input;
        let t = self.theme;
        let mut committed = false;
        if it.pressed {
            self.st.focus = Some(id);
        }
        let focused = self.st.focus == Some(id);
        if focused {
            self.st.focus_seen = self.st.frame;
            for c in input.text.chars().filter(|c| !c.is_control()) {
                if text.chars().count() < max_len {
                    text.push(c);
                }
            }
            for key in &input.keys {
                match key {
                    Key::Backspace => {
                        text.pop();
                    }
                    Key::Enter | Key::Escape | Key::Tab => {
                        self.st.focus = None;
                        committed = true;
                    }
                    _ => {}
                }
            }
            if input.pressed && !it.pressed {
                self.st.focus = None;
                committed = true;
            }
            self.st.redraw = true;
        }
        self.p.rrect(rect, t.radius, t.well);
        self.p.rrect_stroke(rect, t.radius, 1.0, if focused { t.accent } else { t.border });
        let inner = rect.inset_xy(8.0, 0.0);
        self.p.text_in(inner, text, self.text_style());
        if focused && (input.time * 2.0) as u64 % 2 == 0 {
            let x = (inner.x + self.p.text_width(text, self.text_style()) + 1.0).min(inner.right());
            self.p.vline(x, rect.y + 5.0, rect.bottom() - 5.0, t.text);
        }
        if it.hovered {
            self.set_cursor(MouseCursor::Text);
        }
        committed
    }

    /// Wheel-scrolling for a list: returns the current offset (pixels scrolled down) for content
    /// of height `content_h` shown in `view`, and draws a scroll thumb when it overflows.
    pub fn scroll(&mut self, id: u64, view: Rect, content_h: f32) -> f32 {
        let max = (content_h - view.h).max(0.0);
        let hovered = self.pointer_free() && view.contains(self.input.mouse);
        let wheel = if hovered { self.input.wheel.y } else { 0.0 };
        let slot = match self.st.scroll.iter().position(|(i, _)| *i == id) {
            Some(i) => i,
            None => {
                self.st.scroll.push((id, 0.0));
                self.st.scroll.len() - 1
            }
        };
        let offset = (self.st.scroll[slot].1 - wheel * 40.0).clamp(0.0, max);
        self.st.scroll[slot].1 = offset;
        if max > 0.0 {
            let thumb_h = (view.h * view.h / content_h).max(24.0);
            let y = view.y + (view.h - thumb_h) * (offset / max);
            self.p.rrect(Rect::new(view.right() - 5.0, y, 3.0, thumb_h), 1.5, self.theme.text_faint.alpha(0.7));
        }
        offset
    }

    /// Scrolls the list `id` so that the next [`Ui::scroll`] call starts at `offset`.
    pub fn set_scroll(&mut self, id: u64, offset: f32) {
        match self.st.scroll.iter_mut().find(|(i, _)| *i == id) {
            Some(slot) => slot.1 = offset,
            None => self.st.scroll.push((id, offset)),
        }
    }

    /// Draws overlays (the open menu). Called by the window after the app's frame.
    pub(crate) fn finish(&mut self) {
        self.st.tidy(self.input.down);
        // What the user just did may have closed the page that asked for these keys. It takes a frame
        // without it to know, and to give them back.
        let acted = self.input.pressed || self.input.released || !self.input.keys.is_empty();
        self.st.redraw |= acted && self.st.own_keys != KeySet::default();
        let Some(menu) = self.st.menu.take() else { return };
        if !menu.tree.is_empty() {
            self.finish_tree(menu);
            return;
        }
        let input = self.input;
        let t = self.theme;
        let rect = menu.rect;
        self.p.shadow(rect, t.radius, 14.0, Color::BLACK.alpha(0.55));
        self.p.rrect(rect, t.radius, t.panel.mix(t.control, 0.5));
        self.p.rrect_stroke(rect, t.radius, 1.0, t.border);
        let fresh = menu.opened_frame == self.st.frame;
        let mut keep = true;
        for (i, item) in menu.items.iter().enumerate() {
            let row = Rect::new(rect.x + 4.0, rect.y + 4.0 + i as f32 * MENU_ROW, rect.w - 8.0, MENU_ROW);
            let hovered = input.mouse_in && row.contains(input.mouse);
            if hovered {
                self.p.rrect(row, t.radius - 2.0, t.control_hover);
                self.st.cursor = MouseCursor::Hand;
            }
            let selected = menu.selected == Some(i);
            let style = Text::new(t.font, if selected { t.accent } else { t.text });
            self.p.text_in(row.inset_xy(10.0, 0.0), item, style);
            if hovered && input.released && !fresh {
                self.st.menu_choice = Some((menu.owner, i));
                keep = false;
            }
        }
        if !fresh && ((input.pressed && !rect.contains(input.mouse)) || input.key(Key::Escape)) {
            keep = false;
        }
        if keep {
            self.st.menu = Some(menu);
        } else {
            // One more frame so the choice reaches its owner and the menu disappears.
            self.st.redraw = true;
        }
    }

    /// How far the submenus of `items` reach beyond them.
    fn tree_reach(&self, items: &[MenuItem]) -> f32 {
        let beyond = |item: &MenuItem| self.tree_size(&item.children, 0.0).0 - 4.0 + self.tree_reach(&item.children);
        items.iter().filter(|item| !item.children.is_empty()).map(beyond).fold(0.0, f32::max)
    }

    /// Where each open level of a tree menu is: the top level, then one per open submenu,
    /// beside the row that opened it. All go to the right, or all to the left where only that
    /// has room for every one of them, so that none covers another.
    fn tree_levels(&self, menu: &Menu) -> Vec<Rect> {
        let mut levels = vec![menu.rect];
        let reach = self.tree_reach(&menu.tree);
        let leftwards = menu.rect.right() + reach > self.bounds.right() - 4.0 && menu.rect.x - reach >= self.bounds.x + 4.0;
        for (k, &row) in menu.open.iter().enumerate() {
            let items = tree_level(&menu.tree, &menu.open[..=k]);
            if items.is_empty() {
                break;
            }
            let parent = levels[k];
            let (w, h) = self.tree_size(items, 0.0);
            let mut x = parent.right() - 4.0;
            if leftwards || x + w > self.bounds.right() - 4.0 {
                x = (parent.x - w + 4.0).max(self.bounds.x + 4.0);
            }
            let row_y = parent.y + 4.0 + row as f32 * MENU_ROW;
            let y = (row_y - 4.0).min(self.bounds.bottom() - h - 4.0).max(self.bounds.y + 4.0);
            levels.push(Rect::new(x, y, w, h));
        }
        levels
    }

    /// Draws a tree menu and handles the pointer over it.
    fn finish_tree(&mut self, mut menu: Menu) {
        let input = self.input;
        let t = self.theme;
        let fresh = menu.opened_frame == self.st.frame;
        let mut levels = self.tree_levels(&menu);
        menu.open.truncate(levels.len() - 1);

        // The deepest level under the pointer, and the row there.
        let mut hovered = None;
        if input.mouse_in {
            if let Some(k) = (0..levels.len()).rev().find(|&k| levels[k].contains(input.mouse)) {
                let rows = tree_level(&menu.tree, &menu.open[..k]).len();
                hovered = tree_row(levels[k], rows, input.mouse.y).map(|row| (k, row));
            }
        }
        // Resting on a row opens its submenu and closes the ones deeper than it.
        if let Some((k, row)) = hovered {
            let item = &tree_level(&menu.tree, &menu.open[..k])[row];
            menu.open.truncate(k);
            if !item.children.is_empty() && !item.disabled {
                menu.open.push(row);
            }
            levels = self.tree_levels(&menu);
        }

        for (k, level) in levels.iter().enumerate() {
            let items = tree_level(&menu.tree, &menu.open[..k]);
            self.p.shadow(*level, t.radius, 14.0, Color::BLACK.alpha(0.55));
            self.p.rrect(*level, t.radius, t.panel.mix(t.control, 0.5));
            self.p.rrect_stroke(*level, t.radius, 1.0, t.border);
            for (i, item) in items.iter().enumerate() {
                let row = Rect::new(level.x + 4.0, level.y + 4.0 + i as f32 * MENU_ROW, level.w - 8.0, MENU_ROW);
                let lit = hovered == Some((k, i)) || menu.open.get(k) == Some(&i);
                if lit && !item.disabled {
                    self.p.rrect(row, t.radius - 2.0, t.control_hover);
                    self.st.cursor = MouseCursor::Hand;
                }
                let mut text = row.inset_xy(10.0, 0.0);
                if let Some(color) = item.swatch {
                    let chip = text.take_left(20.0);
                    self.p.rrect(Rect::new(chip.x, chip.y + (chip.h - 12.0) * 0.5, 12.0, 12.0), 3.0, color);
                }
                if !item.children.is_empty() {
                    let c = Pos::new(text.right() - 4.0, row.y + MENU_ROW * 0.5);
                    let points = [Pos::new(c.x - 2.0, c.y - 4.0), Pos::new(c.x + 2.0, c.y), Pos::new(c.x - 2.0, c.y + 4.0)];
                    self.p.polyline(&points, 1.5, if item.disabled { t.text_faint } else { t.text_dim });
                    text.take_right(16.0);
                }
                let color = if item.disabled { t.text_faint } else { t.text };
                self.p.text_in(text, &item.label, Text::new(t.font, color));
            }
        }

        let mut keep = true;
        if let (Some((k, row)), true, false) = (hovered, input.released, fresh) {
            let item = &tree_level(&menu.tree, &menu.open[..k])[row];
            if item.children.is_empty() && !item.disabled {
                let mut path = menu.open[..k].to_vec();
                path.push(row);
                self.st.tree_choice = Some((menu.owner, path));
                keep = false;
            }
        }
        let outside = !levels.iter().any(|l| l.contains(input.mouse));
        if !fresh && ((input.pressed && outside) || input.key(Key::Escape)) {
            keep = false;
        }
        if keep {
            self.st.menu = Some(menu);
        } else {
            self.st.redraw = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_is_free_again_when_what_was_dragged_is_gone() {
        let mut st = UiState { active: Some(7), ..UiState::default() };
        st.tidy(true);
        assert_eq!(st.active, Some(7), "still held");
        st.tidy(false);
        assert_eq!(st.active, None);
    }

    #[test]
    fn a_text_field_that_is_not_drawn_loses_the_keyboard() {
        let mut st = UiState { frame: 10, ..UiState::default() };
        st.give_focus(7);
        st.tidy(false);
        st.frame = 11;
        st.tidy(false);
        assert!(st.focus.is_some() && st.redraw, "it may still come");
        st.focus_seen = 11;
        st.frame = 12;
        st.tidy(false);
        assert!(st.focus.is_some());
        st.frame = 13;
        st.tidy(false);
        assert!(!st.wants_keyboard());
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        let a = Ui::id("speed");
        assert_eq!(a, Ui::id("speed"));
        assert_ne!(a, Ui::id("depth"));
        let rows: std::collections::HashSet<u64> = (0..100).map(|i| Ui::id_n(a, i)).collect();
        assert_eq!(rows.len(), 100);
    }

    #[test]
    fn a_tree_menu_path_leads_to_the_rows_of_its_submenu_and_rows_are_found_by_height() {
        let tree = vec![
            MenuItem::new("Copy"),
            MenuItem::submenu("Colour", vec![MenuItem::new("Red"), MenuItem::submenu("More", vec![MenuItem::new("Teal")])]),
        ];
        assert_eq!(tree_level(&tree, &[]).len(), 2);
        assert_eq!(tree_level(&tree, &[1])[0].label, "Red");
        assert_eq!(tree_level(&tree, &[1, 1])[0].label, "Teal");
        assert!(tree_level(&tree, &[0]).is_empty(), "a plain row has no submenu");
        assert!(tree_level(&tree, &[7]).is_empty(), "a row out of range has none either");
        let level = Rect::new(0.0, 100.0, 120.0, 2.0 * MENU_ROW + 8.0);
        assert_eq!(tree_row(level, 2, 100.0 + 4.0 + 1.0), Some(0));
        assert_eq!(tree_row(level, 2, 100.0 + 4.0 + MENU_ROW + 1.0), Some(1));
        assert_eq!(tree_row(level, 2, 100.0 + 2.0), None, "the margin above the first row");
        assert_eq!(tree_row(level, 2, 100.0 + 4.0 + 2.0 * MENU_ROW + 1.0), None);
    }

    #[test]
    fn dropped_files_go_to_the_first_target_that_contains_them() {
        let input = Input {
            dropped: vec!["a.wav".into(), "b.wav".into()],
            drop_pos: Pos::new(50.0, 50.0),
            ..Input::default()
        };
        let mut taken = false;
        let elsewhere = claim_drop(&input, &mut taken, Rect::new(200.0, 0.0, 50.0, 50.0));
        assert!(elsewhere.files.is_empty());
        let top = claim_drop(&input, &mut taken, Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(top.files.len(), 2);
        let below = claim_drop(&input, &mut taken, Rect::new(0.0, 0.0, 200.0, 200.0));
        assert!(below.files.is_empty());
    }

    #[test]
    fn hovering_files_light_up_every_target_under_them() {
        let input = Input { drag: Some(Pos::new(10.0, 10.0)), ..Input::default() };
        let mut taken = false;
        assert!(claim_drop(&input, &mut taken, Rect::new(0.0, 0.0, 20.0, 20.0)).hovered);
        assert!(claim_drop(&input, &mut taken, Rect::new(0.0, 0.0, 100.0, 100.0)).hovered);
        assert!(!claim_drop(&input, &mut taken, Rect::new(50.0, 50.0, 10.0, 10.0)).hovered);
        assert!(!claim_drop(&Input::default(), &mut taken, Rect::new(0.0, 0.0, 20.0, 20.0)).hovered);
    }
}
