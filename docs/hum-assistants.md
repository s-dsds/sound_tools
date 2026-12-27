# Letting an assistant work on your song

Hum can let an AI assistant (Claude, ChatGPT, Codex) read and change the song you have open. You talk to the assistant in
its own program; it works in Hum, and you watch the song change. It is off until you turn it on.

It works with programs installed on this computer. The web sites and phone apps cannot reach Hum.

## 1. Allow it in Hum

Start Hum, press F12 twice for the setup screen, and switch **Assistants** on. As long as it is on, Hum answers to
programs that you yourself run on this computer, and to nobody else.

## 2. Tell the assistant's program about Hum

You do this once. Write the **full path** of Hum where it says `/full/path/hum`; `which hum` or `realpath hum` in a
terminal shows it.

**Claude Code**

```
claude mcp add --scope user hum -- /full/path/hum mcp
```

`claude mcp get hum` shows whether it connects.

**Claude Desktop**: Settings, Developer, Edit Config. The file (`~/.config/Claude/claude_desktop_config.json`) must then hold:

```json
{ "mcpServers": { "hum": { "command": "/full/path/hum", "args": ["mcp"] } } }
```

If other programs are in there already, add only the part `"hum": { ... }` beside them, with a comma between. Then quit
Claude Desktop and start it again.

**ChatGPT desktop**: Settings, MCP servers, Add server, STDIO. Name `hum`, command `/full/path/hum`, argument `mcp`.
Save, then Restart.

**Codex**, or ChatGPT desktop without its window (they share one setup):

```
codex mcp add hum -- /full/path/hum mcp
```

or by hand in `~/.codex/config.toml`:

```toml
[mcp_servers.hum]
command = "/full/path/hum"
args = ["mcp"]
tool_timeout_sec = 300
```

The last line lets long work, like rendering a song, take five minutes instead of one.

## 3. Ask for something

Keep Hum open and write, for example:

- "What is in the song that is open in Hum?"
- "Write a jungle break over 64 rows in a new pattern."
- "The bass fights with the kick. Find out where and fix it."

The assistant reads the song as text (machines, cables, patterns, the arrangement) and can ask for a picture of any
screen. What exactly it can do is the list of tools of your version of Hum: its program shows them (in Claude Code and
Codex: `/mcp`), and `hum tools` in a terminal lists those that work on songs. It cannot hear: it goes by what you tell it
and by what Hum measures. It loads sounds only from the song's folder and from the folders you last used on the files
screen.

Your song stays yours: every change that the assistant makes to it is one step of undo, like your own. Undo does not
reach back behind the opening of another song, though. So if you have changed something yourself and not saved it when the
assistant opens another song, Hum first puts a copy of yours aside and says where it is. The copy is the first in the list
of songs you opened last, and the next start of Hum opens it if you open or save no other song before. If no copy can be
made, your song stays open. What only the assistant has changed is not kept.

While something it asked for takes long, a render or a measurement, the last line of the window says how far it is. Esc
gives it up, and whatever else the assistant had asked for by then is not begun.

What the assistant reads of the song is sent to the company that runs it, as everything is that you write to it.

## Turning it off

- **For now**: switch **Assistants** off in Hum. A connected assistant is cut off at once. A render or
  measurement of its that is going on has to be over first: Esc gives it up.
- **For good**: remove the entry again: `claude mcp remove hum`, `codex mcp remove hum`, or delete the part you added
  to the file.

## If it does not work

| The assistant says | Do this |
|---|---|
| Hum is not running, or assistants are not allowed in it | Start Hum, switch **Assistants** on, ask again |
| Hum is running but does not answer | It may be busy (a long render or measurement), or a window in it may be waiting for you |
| Hum was closed, or stopped allowing assistants, before it answered | Start it again; have the assistant read the song before it goes on |
| It is connected through another version of Hum | Restart the assistant's program; check that the path is that of the Hum you run |
| It knows no tool named hum | Restart its program after changing its settings; check the path |
| Hum says another Hum is already open to assistants | Only one Hum at a time can be. Close the other one, or turn it off there |

If Hum runs but is never found, the two may be looking in different places: Hum waits in the folder `hum` in
`$XDG_RUNTIME_DIR`, or in `/run/user/<your number>` where that is not set. If you have set that variable to something
unusual, give it to the assistant's program too: `--env XDG_RUNTIME_DIR=...` after `hum` in the two commands above,
`"env": { "XDG_RUNTIME_DIR": "..." }` in the JSON file.
