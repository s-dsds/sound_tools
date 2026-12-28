//! Lists, menus, prompts, tabs and buttons, driven by keys and mouse.

mod common;
use common::*;
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::*;
use hum_screen::{Cells, Theme};

const T: &Theme = &Theme::AMBER;

fn list(n: usize) -> List {
    List::new((0..n).map(|i| format!("Item {i}")))
}

#[test]
fn a_list_moves_its_selection_and_stops_at_the_ends() {
    let mut l = list(30);
    let mut s = screen(240, 160);
    l.draw(&mut s, T, Cells::new(0, 0, 20, 10), true);
    for (name, reply) in [
        ("Up", Reply::Used), ("Down", Reply::Changed(1)), ("PageDown", Reply::Changed(10)), ("End", Reply::Changed(29)),
        ("Down", Reply::Used), ("PageUp", Reply::Changed(20)), ("Enter", Reply::Chosen(20)), ("Home", Reply::Changed(0)),
        ("Esc", Reply::Cancelled), ("F1", Reply::Ignored), ("Tab", Reply::Ignored),
    ]
    {
        assert_eq!(l.key(&key(name)), reply, "{name}");
    }
    let mut empty = list(0);
    assert_eq!((empty.key(&key("Down")), empty.key(&key("Enter")), empty.selected()), (Reply::Used, Reply::Used, None));
}

#[test]
fn a_list_shows_the_selected_item_and_scrolls_under_the_mouse() {
    let mut l = list(30);
    let mut s = screen(240, 160);
    let at = Cells::new(1, 1, 12, 5);
    l.draw(&mut s, T, at, true);
    assert_eq!(s.text_at(1, 1, 12), "Item 0     █");
    for _ in 0..7 {
        l.key(&key("Down"));
    }
    l.draw(&mut s, T, at, true);
    assert_eq!((s.find("Item 3"), s.find("Item 7")), (Some((1, 1)), Some((1, 5))));
    assert_eq!(s.cell(1, 5).unwrap().bg, T.accent);
    l.mouse(&MouseEvent::wheel(20, 30, -1.0));
    l.draw(&mut s, T, at, true);
    assert_eq!(s.find("Item 6"), Some((1, 1)), "three rows for a line of the wheel");
    assert_eq!(l.mouse(&MouseEvent::down(20, 3 * 16)), Reply::Changed(8));
    assert_eq!(l.mouse(&MouseEvent::down(20, 3 * 16).clicked(2)), Reply::Chosen(8));
    l.mouse(&MouseEvent::down(12 * 8 + 1, 2 * 16 + 1));
    l.mouse(&MouseEvent::moved(12 * 8 + 1, 900));
    l.mouse(&MouseEvent::up(12 * 8 + 1, 900));
    l.draw(&mut s, T, at, false);
    assert_eq!(s.text_at(1, 5, 12), "Item 29    █", "the scroll bar was pulled to the end");
    assert_eq!(l.selected(), Some(8));
}

#[test]
fn typing_finds_an_item() {
    let mut l = List::new(["Bass", "Kick", "Kit snare", "Snare", "Étoile", "Snap"]);
    let send = |l: &mut List, text: &str| typed(text).map(|e| l.key(&e)).last().unwrap();
    assert_eq!(send(&mut l, "k"), Reply::Changed(1));
    assert_eq!(send(&mut l, "it"), Reply::Changed(2));
    assert_eq!(l.typed(), "kit");
    assert_eq!(l.key(&key("Esc")), Reply::Used, "gives the search up first");
    send(&mut l, "sna");
    assert_eq!(l.selected(), Some(3), "a beginning before a middle");
    assert_eq!(send(&mut l, "p"), Reply::Changed(5));
    assert_eq!(send(&mut l, "x"), Reply::Used);
    assert_eq!(l.typed(), "snap", "what leads nowhere is not taken");
    l.key(&key("Home"));
    assert_eq!(l.typed(), "", "moving on begins anew");
    assert_eq!(send(&mut l, "É"), Reply::Changed(4));
    l.key(&key("Home"));
    assert_eq!(l.key(&key("Space")), Reply::Ignored, "the space bar starts no search: it plays");
    assert_eq!(send(&mut l, "kit s"), Reply::Used);
    assert_eq!((l.typed(), l.selected()), ("kit s", Some(2)));
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Render,
    Delete,
    Follow,
    Wire,
}

fn menu() -> Menu<Do> {
    Menu::new([
        MenuItem::new("Render pattern", Do::Render).with_shortcut("Ctrl+R"),
        MenuItem::new("Delete", Do::Delete).with_shortcut("Del").enabled(false),
        MenuItem::separator(),
        MenuItem::new("Follow playback", Do::Follow).checked(true),
        MenuItem::new("Wire to\u{2026}", Do::Wire),
    ])
}

#[test]
fn a_menu_is_walked_with_the_arrows_over_what_can_be_chosen() {
    let mut m = menu();
    assert_eq!(m.key(&key("Enter")), Reply::Chosen(Do::Render));
    m.key(&key("Down"));
    assert_eq!(m.key(&key("Enter")), Reply::Chosen(Do::Follow));
    m.key(&key("Down"));
    m.key(&key("Down"));
    assert_eq!(m.key(&key("Enter")), Reply::Chosen(Do::Render), "round and round");
    m.key(&key("Up"));
    assert_eq!(m.key(&key("Enter")), Reply::Chosen(Do::Wire));
    m.key(&typed("f").next().unwrap());
    assert_eq!(m.key(&key("Enter")), Reply::Chosen(Do::Follow));
    assert_eq!(m.key(&key("Ctrl+R")), Reply::Chosen(Do::Render), "the shortcut works while the menu shows it");
    assert_eq!((m.key(&key("Delete")), m.key(&key("F5"))), (Reply::Used, Reply::Used), "nothing goes past an open menu");
    assert_eq!(m.key(&key("Esc")), Reply::Cancelled);
}

#[test]
fn a_menu_or_prompt_with_nothing_to_choose_can_still_be_left() {
    let mut empty: Menu<Do> = Menu::new([]);
    let mut bare = Prompt::new("Wait", "", &[]);
    let mut s = screen(320, 160);
    empty.draw(&mut s, T, 0, 0);
    bare.draw(&mut s, T);
    for name in ["Up", "Down", "Home", "End", "Enter", "X", "Tab", "Left", "Right"] {
        assert_eq!(empty.key(&key(name)), Reply::Used, "{name}");
        assert_eq!(bare.key(&key(name)), Reply::Used, "{name}");
    }
    assert_eq!((empty.key(&key("Esc")), bare.key(&key("Esc"))), (Reply::Cancelled, Reply::Cancelled));
}

/// The first and the last line of a screen are not the view's: what it draws is cut there.
#[test]
fn a_menu_that_is_too_long_scrolls_and_keeps_off_the_lines_around_the_view() {
    let mut m = Menu::new((0..30).map(|i| MenuItem::new(&format!("Item {i:02}"), i)));
    let mut s = screen(320, 160);
    let mut draw = |m: &mut Menu<i32>| {
        s.clear(T.background);
        s.clipped(Cells::new(0, 1, 40, 8).pixels(hum_screen::Font::Tall), |s| m.draw(s, T, 4, 5));
        let text = s.dump_text();
        (0..10).map(|row| text.lines().nth(row).unwrap_or_default().trim().to_owned()).collect::<Vec<_>>()
    };
    let lines = draw(&mut m);
    assert_eq!((lines[0].as_str(), lines[9].as_str()), ("", ""));
    assert_eq!(lines[1..9].join("\n"), "\
┌───────────┐
│   Item 00 │
│   Item 01 │
│   Item 02 │
│   Item 03 │
│   Item 04 │
│   Item 05 │
└── ▼ more ─┘");
    m.key(&key("Up"));
    let lines = draw(&mut m);
    assert_eq!((lines[1].as_str(), lines[7].as_str(), lines[8].as_str()), ("┌── ▲ more ─┐", "│   Item 29 │", "└───────────┘"));
    m.key(&key("Home"));
    draw(&mut m);
    // The wheel looks further without choosing, and the pointer chooses what is there now.
    let wheel = MouseEvent { kind: MouseKind::Wheel { x: 0.0, y: -2.0 }, ..MouseEvent::down(60, 40) };
    m.mouse(&wheel);
    assert!(draw(&mut m)[2].contains("Item 06"));
    m.mouse(&MouseEvent::down(60, 40));
    assert_eq!(m.mouse(&MouseEvent::up(60, 40)), Reply::Chosen(6));
    // The lower edge is no item, though one is below it.
    m.mouse(&MouseEvent::down(60, 135));
    assert_eq!(m.mouse(&MouseEvent::up(60, 135)), Reply::Used);
}

#[test]
fn a_menu_shows_its_shortcuts_and_stays_on_the_screen() {
    let mut m = menu();
    let mut s = screen(320, 160);
    m.draw(&mut s, T, 1, 1);
    let lines: Vec<String> = s.dump_text().lines().map(str::to_string).collect();
    assert_eq!(lines[1..8], [
        " ┌───────────────────────────┐",
        " │   Render pattern   Ctrl+R │",
        " │   Delete           Delete │",
        " ├───────────────────────────┤",
        " │ ✓ Follow playback         │",
        " │   Wire to…                │",
        " └───────────────────────────┘",
    ]);
    assert_eq!((s.cell(5, 2).unwrap().bg, s.cell(5, 3).unwrap().fg), (T.accent, T.faint));
    s.clear(T.background);
    m.draw(&mut s, T, 38, 9);
    assert_eq!(s.find("┌"), Some((11, 3)));
}

#[test]
fn a_menu_keeps_inside_the_clip_and_one_longer_than_that_shows_the_part_around_what_is_selected() {
    let mut s = screen(320, 160);
    s.push_clip(hum_screen::Rect::new(0, 16, 320, 128));
    menu().draw(&mut s, T, 0, 9);
    assert_eq!(s.find("Render pattern").unwrap().1, 3, "its frame ends where the clip does");
    s.pop_clip();
    s.clear(T.background);
    s.push_clip(hum_screen::Rect::new(0, 16, 320, 96));
    let mut long = Menu::new((0..12).map(|i| MenuItem::new(&format!("Item {i}"), i)));
    long.draw(&mut s, T, 0, 0);
    assert!(s.find("Item 0").is_some() && s.find("Item 3").is_some() && s.find("Item 4").is_none(), "{}", s.dump_text());
    assert!(s.find("▼").is_some() && s.find("▲").is_none());
    long.key(&key("End"));
    s.clear(T.background);
    long.draw(&mut s, T, 0, 0);
    assert!(s.find("Item 11").is_some() && s.find("Item 7").is_none() && s.find("▲").is_some());
    let (x, y) = s.find_px("Item 9").unwrap();
    long.mouse(&MouseEvent::down(x + 4, y + 8));
    assert_eq!(long.mouse(&MouseEvent::up(x + 4, y + 8)), Reply::Chosen(9));
}

#[test]
fn a_menu_is_used_with_the_mouse() {
    let mut m = menu();
    let mut s = screen(320, 160);
    m.draw(&mut s, T, 0, 0);
    let at = |s: &hum_screen::Screen, text: &str| s.find_px(text).map(|(x, y)| (x + 4, y + 8)).unwrap();
    // The button that opened the menu comes up where it went down.
    let right_up = MouseEvent { kind: MouseKind::Up(MouseButton::Right), ..MouseEvent::up(20, 20) };
    assert_eq!(m.mouse(&right_up), Reply::Used);
    let (x, y) = at(&s, "Wire");
    m.mouse(&MouseEvent::moved(x, y));
    assert_eq!(m.mouse(&MouseEvent::up(x, y)), Reply::Chosen(Do::Wire));
    let (x, y) = at(&s, "Delete");
    m.mouse(&MouseEvent::down(x, y));
    assert_eq!(m.mouse(&MouseEvent::up(x, y)), Reply::Used, "not to be chosen");
    assert_eq!(m.mouse(&MouseEvent::down(310, 150)), Reply::Cancelled);
}

#[test]
fn a_prompt_is_answered_with_a_letter_an_arrow_or_the_mouse() {
    let message = "The song has changes that are not saved. Save them first?";
    let mut p = Prompt::new("Quit", message, &["Save", "Discard", "Cancel"]);
    assert_eq!((p.key(&key("Enter")), p.key(&key("Esc"))), (Reply::Chosen(0), Reply::Cancelled));
    assert_eq!(p.key(&key("F5")), Reply::Used);
    p.key(&key("Right"));
    assert_eq!(p.key(&key("Enter")), Reply::Chosen(1));
    p.key(&key("Tab"));
    p.key(&key("Tab"));
    assert_eq!(p.key(&key("Enter")), Reply::Chosen(0));
    p.key(&key("Shift+Tab"));
    assert_eq!(p.key(&key("Space")), Reply::Chosen(2));
    assert_eq!(p.key(&key("D")), Reply::Chosen(1));
    let mut s = screen(640, 320);
    p.draw(&mut s, T);
    let text = s.dump_text();
    assert!(text.contains(" Quit ") && text.contains("not saved. Save them  ║") && text.contains("║  first? "), "{text}");
    let (x, y) = s.find_px("Discard").unwrap();
    p.mouse(&MouseEvent::down(x + 2, y + 2));
    assert_eq!(p.mouse(&MouseEvent::up(x + 2, y + 2)), Reply::Chosen(1));
    assert_eq!(p.mouse(&MouseEvent::down(1, 1)), Reply::Used, "it has to be answered");
}

#[test]
fn a_prompt_for_a_name_gives_the_name() {
    let mut p = TextPrompt::new("Rename", "Name of the pattern", "Pattern 01");
    let mut clip = String::new();
    for event in typed("Break") {
        p.key(&event, &mut clip);
    }
    assert_eq!(p.key(&key("Enter"), &mut clip), Reply::Chosen("Break".to_string()), "what is there is selected at first");
    let mut s = screen(640, 320);
    p.draw(&mut s, T);
    assert!(s.find("Name of the pattern").is_some() && s.find("Break").is_some());
    p.key(&key("Tab"), &mut clip);
    p.key(&key("Tab"), &mut clip);
    assert_eq!(p.key(&key("Enter"), &mut clip), Reply::Cancelled, "the button for it");
    p.key(&key("Tab"), &mut clip);
    p.key(&key("X"), &mut clip);
    assert_eq!(p.key(&key("Enter"), &mut clip), Reply::Chosen("Breakx".to_string()));
    assert_eq!(p.key(&key("Esc"), &mut clip), Reply::Cancelled);
}

#[test]
fn tabs_buttons_and_toggles_answer_to_keys_and_mouse() {
    let mut s = screen(320, 64);
    let mut tabs = Tabs::new(["Pattern", "Machines", "Sample"]);
    tabs.draw(&mut s, T, Cells::new(0, 0, 40, 1), true);
    assert_eq!(s.text_at(0, 0, 28), " Pattern │ Machines │ Sample");
    let rights = [(); 3].map(|()| tabs.key(&key("Right")));
    assert_eq!(rights, [Reply::Changed(1), Reply::Changed(2), Reply::Used]);
    let (x, y) = s.find_px("Machines").unwrap();
    assert_eq!((tabs.mouse(&MouseEvent::down(x, y)), tabs.selected()), (Reply::Changed(1), 1));

    let mut button = Button::new("Render");
    button.draw(&mut s, T, Cells::new(0, 1, 10, 1), false);
    assert_eq!(s.text_at(0, 1, 10), "  Render  ");
    let replies = ["Enter", "Space", "A"].map(|name| button.key(&key(name)));
    assert_eq!(replies, [Reply::Chosen(()), Reply::Chosen(()), Reply::Ignored]);
    assert_eq!(button.mouse(&MouseEvent::down(5, 20)), Reply::Used);
    assert_eq!(button.mouse(&MouseEvent::up(5, 60)), Reply::Used, "let go elsewhere");
    button.mouse(&MouseEvent::down(5, 20));
    assert_eq!(button.mouse(&MouseEvent::up(5, 20)), Reply::Chosen(()));
    assert_eq!(button.mouse(&MouseEvent::up(5, 20)), Reply::Ignored);

    let mut toggle = Toggle::new("Loop", false);
    toggle.draw(&mut s, T, Cells::new(0, 2, 10, 1), false);
    assert_eq!(s.text_at(0, 2, 10), "□ Loop    ");
    assert_eq!(toggle.key(&key("Space")), Reply::Changed(true));
    assert_eq!(toggle.mouse(&MouseEvent::down(5, 40)), Reply::Changed(false));
    toggle.key(&key("Enter"));
    toggle.draw(&mut s, T, Cells::new(0, 2, 10, 1), false);
    assert_eq!(s.text_at(0, 2, 6), "■ Loop");
}

#[test]
fn a_scroll_bar_shows_and_moves_the_part_that_is_seen() {
    let mut s = screen(80, 160);
    let mut bar = ScrollBar::vertical(100, 25);
    let at = Cells::new(0, 0, 1, 8);
    let thumb = |s: &hum_screen::Screen| (0..8).map(|row| s.text_at(0, row, 1)).collect::<String>();
    bar.draw(&mut s, T, at, true);
    assert_eq!(thumb(&s), "██││││││");
    let replies = ["Up", "PageDown", "End"].map(|name| bar.key(&key(name)));
    assert_eq!(replies, [Reply::Used, Reply::Changed(25), Reply::Changed(75)]);
    bar.draw(&mut s, T, at, true);
    assert_eq!(thumb(&s), "││││││██");
    assert_eq!(bar.mouse(&MouseEvent::down(3, 7 * 16)), Reply::Used, "taking hold of it does not move it");
    assert_eq!(bar.mouse(&MouseEvent::moved(3, -50)), Reply::Changed(0));
    bar.mouse(&MouseEvent::up(3, -50));
    assert_eq!(bar.mouse(&MouseEvent::down(3, 7 * 16)), Reply::Changed(25), "beside it: one page");
    bar.set_range(10, 25);
    assert_eq!(bar.position(), 0);
    let mut level = ScrollBar::horizontal(1000, 10);
    level.draw(&mut s, T, Cells::new(0, 9, 10, 1), false);
    assert_eq!(s.text_at(0, 9, 10), "█─────────", "never too small to grab");
}

#[test]
fn a_meter_jumps_up_falls_slowly_and_remembers_clipping() {
    let mut m = Meter::new();
    let mut s = screen(80, 16);
    let mut bright = |m: &mut Meter| {
        s.clear(BG);
        m.draw(&mut s, T, Cells::new(0, 0, 10, 1));
        (0..80).filter(|x| [T.audio, T.accent, T.record].contains(&s.get(*x, 8).unwrap())).count()
    };
    assert_eq!(bright(&mut m), 0);
    m.feed(1.0, 0.0);
    let full = bright(&mut m);
    assert!(full > 60, "{full}");
    m.feed(0.0, 0.1);
    let later = bright(&mut m);
    assert!(later < full && later > full / 2, "{later}");
    assert!((m.peak_db() - 0.0).abs() < 0.01 && !m.clipped());
    m.feed(1.2, 0.01);
    m.feed(0.0, 30.0);
    assert!(m.clipped() && bright(&mut m) > 0, "only the mark for it is left");
    assert_eq!(m.mouse(&MouseEvent::down(4, 4)), Reply::Used);
    assert!(!m.clipped() && bright(&mut m) == 0);
}

#[test]
fn a_status_line_keeps_its_right_side_and_cuts_the_left() {
    let mut s = screen(40 * 8, 16);
    let line = StatusLine {
        left: vec![Span::new("Pattern 0A", T.text), Span::new("saved as /home/songs/a-long-name.hum", T.dim)],
        right: vec![Span::new("CPU 12%", T.live)],
    };
    line.draw(&mut s, T, Cells::new(0, 0, 40, 1));
    assert_eq!(s.text_at(0, 0, 40), " Pattern 0A │ saved as /home/s… CPU 12% ");
    assert_eq!((s.cell(1, 0).unwrap().fg, s.cell(33, 0).unwrap().fg), (T.text, T.live));
}

#[test]
fn tab_walks_through_a_group_of_widgets_and_back() {
    let mut focus = Focus::new(3);
    assert!(focus.is(0));
    assert!(focus.key(&key("Tab")) && focus.key(&key("Tab")) && focus.is(2));
    assert!(focus.key(&key("Tab")) && focus.is(0));
    assert!(focus.key(&key("Shift+Tab")) && focus.is(2));
    assert!(!focus.key(&key("Enter")) && !focus.key(&key("Ctrl+Tab")));
    focus.set(1);
    assert_eq!(focus.at(), 1);
    focus.set_count(1);
    assert_eq!(focus.at(), 0);
}

#[test]
fn the_name_and_the_detail_of_an_item_never_lie_over_each_other() {
    use hum_screen::widgets::ListItem;
    let mut s = screen(320, 64);
    let mut row = |detail: &str, cols: i32| {
        let mut l = List::new([ListItem::new("Default output", detail)]);
        l.draw(&mut s, T, Cells::new(0, 0, cols, 1), false);
        s.text_at(0, 0, cols).trim_end().to_owned()
    };
    assert_eq!(row("a sound server", 30).split_whitespace().collect::<Vec<_>>().join(" "), "Default output a sound server");
    let narrow = row("a sound server", 26);
    assert!(narrow.starts_with("Default output ") && narrow.ends_with('…'), "{narrow}");
    assert_eq!(row("a sound server", 17), "Default output", "of two letters one could not read anything");
}
