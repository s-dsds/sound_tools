//! Pictures of the screens: what the assistants' tool `look` and `hum shot` have in common.

use hum_app::App;
use hum_mcp::Reply;
use hum_ops::{Effect, Tool};
use hum_ui::Which;
use serde_json::{json, Value};

pub const VIEWS: [(&str, Which); 10] = [
    ("pattern", Which::Pattern),
    ("machines", Which::Machines),
    ("instruments", Which::Instruments),
    ("samples", Which::Samples),
    ("arrange", Which::Arrange),
    ("song", Which::Song),
    ("files", Which::Files),
    ("setup", Which::Setup),
    ("help", Which::Help),
    ("messages", Which::Messages),
];

/// A small window with letters of double size, and more than any screen has.
const SIZES: [std::ops::RangeInclusive<i32>; 2] = [320..=8192, 200..=8192];
/// Assistants see pictures at about this size; a larger one would be made smaller, and the letters unreadable.
const SEEN: [i32; 2] = [1280, 800];

pub const LOOK: &str = "look";

pub fn view(name: &str) -> Result<Which, String> {
    let known = VIEWS.iter().find(|(known, _)| *known == name).map(|(_, which)| *which);
    known.ok_or_else(|| format!("there is no view \"{name}\". They are: {}.", VIEWS.map(|(name, _)| name).join(", ")))
}

/// Reads "1600x1000".
pub fn size(given: &str) -> Result<[i32; 2], String> {
    let numbers = given.split_once('x').and_then(|(width, height)| Some([width.parse().ok()?, height.parse().ok()?]));
    let fits = |size: &[i32; 2]| size.iter().zip(&SIZES).all(|(size, sizes)| sizes.contains(size));
    numbers.filter(fits).ok_or_else(|| format!("must be like 1600x1000, from 320x200 to 8192x8192, not \"{given}\"."))
}

/// For the list. It needs the window, which no [`Workspace`](hum_ops::Workspace) has: the window program answers it with [`look`].
pub fn tool() -> Tool {
    let names = VIEWS.map(|(name, _)| name);
    Tool {
        name: LOOK,
        title: "Look at a screen",
        description: "A picture of what the user sees in Hum's window, or of another of its screens. Use it to see where the user is, to check \
                      that machines and cables are laid out clearly, or when the user speaks of something on the screen. It does not change \
                      what the user sees. For the song itself, song_read and pattern_read say more and are exact."
            .into(),
        schema: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "view": {"type": "string", "enum": names, "description": "The screen to draw; without it, the one in front of the user"},
                "size": {"type": "string", "default": "1280x800", "description": "Width and height in pixels, from 320x200"}
            }
        }),
        effect: Effect::Reads,
        idempotent: true,
        run: |_, _| Err("There is no window to look at here. \"hum shot\" draws a screen of a song without one.".to_owned()),
    }
}

/// The answer to a call of the tool.
pub fn look(app: &mut App, arguments: &Value) -> Reply {
    let asked = || -> Result<(Option<Which>, [i32; 2]), String> {
        if let Some(other) = arguments.as_object().and_then(|all| all.keys().find(|key| !["view", "size"].contains(&key.as_str()))) {
            return Err(format!("There is no argument \"{other}\". The arguments are: view, size."));
        }
        let text = |name: &str| match &arguments[name] {
            Value::Null => Ok(None),
            Value::String(text) => Ok(Some(text.clone())),
            _ => Err(format!("{name} must be text.")),
        };
        let which = text("view")?.map(|name| view(&name)).transpose().map_err(|why| format!("Nothing was drawn: {why}"))?;
        let size = text("size")?.map(|given| size(&given)).transpose().map_err(|why| format!("Nothing was drawn: size {why}"))?;
        Ok((which, size.unwrap_or(SEEN)))
    };
    match asked() {
        Ok((which, [width, height])) => {
            let front = app.in_front();
            let name = |which: Which| VIEWS.iter().find(|(_, known)| *known == which).map_or("", |(name, _)| *name);
            let png = app.picture(which, width, height).to_png();
            let shown = which.unwrap_or(front);
            let text = match shown == front {
                true => format!("The screen \"{}\", which is in front of the user.", name(shown)),
                false => format!("The screen \"{}\". In front of the user is \"{}\".", name(shown), name(front)),
            };
            Reply::text(text).with_png(png)
        }
        Err(why) => Reply::error(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_view_misc::Settings;

    fn app() -> App {
        App::new(Box::new(hum_link::Fake::new()), Settings::default(), "/dev/null/none".into())
    }

    fn dimensions(reply: &Reply) -> (u32, u32) {
        let png = reply.png.as_ref().expect("a picture");
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (number(16), number(20))
    }

    #[test]
    fn looking_draws_any_screen_and_leaves_the_users_where_it_is() {
        let mut app = app();
        let front = look(&mut app, &json!({}));
        assert_eq!((dimensions(&front), front.text.as_str()), ((1280, 800), "The screen \"pattern\", which is in front of the user."));
        let machines = look(&mut app, &json!({"view": "machines", "size": "800x600"}));
        assert_eq!(dimensions(&machines), (800, 600));
        assert_eq!(machines.text, "The screen \"machines\". In front of the user is \"pattern\".");
        assert_ne!(machines.png, look(&mut app, &json!({"size": "800x600"})).png);
        assert_eq!(app.in_front(), Which::Pattern);
    }

    #[test]
    fn a_wrong_argument_is_answered_with_what_would_be_right() {
        let mut app = app();
        for (arguments, why) in [
            (json!({"view": "mixer"}), "there is no view \"mixer\". They are: pattern, machines,"),
            (json!({"size": "10x10"}), "size must be like 1600x1000"),
            (json!({"size": 5}), "size must be text."),
            (json!({"screen": "pattern"}), "There is no argument \"screen\"."),
        ] {
            let told = look(&mut app, &arguments);
            assert!(told.is_error && told.png.is_none() && told.text.contains(why), "{told:?}");
        }
    }
}
