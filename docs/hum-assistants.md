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
Codex: `/mcp`), and `hum tools` in a terminal lists those that work on songs, 29 with the guide. It cannot hear: it goes by what you tell it
and by what Hum measures: loudness and peaks, how bright a mix is and which band stands out, how wide it is, which machines are
in each other's way, and how much distortion a switch or a knob adds ("measure the chorus without the colour on the desk"). It is
told of notes that sound on for bars after their pattern and of outputs without a cable, but
[not of every note that hangs](hum.md#arrangement-f11). Which files it may read and write is told below.

Your song stays yours: every change that the assistant makes to it is one step of undo, like your own. Undo does not
reach back behind the opening of another song, though. So if you have changed something yourself and not saved it when the
assistant opens another song, Hum first puts a copy of yours aside and says where it is. The copy is the first in the list
of songs you opened last, and the next start of Hum opens it if you open or save no other song before. If no copy can be
made, your song stays open. What only the assistant has changed is not kept.

While something it asked for takes long, a render or a measurement, the last line of the window says how far it is. Esc
gives it up, and whatever else the assistant had asked for by then is not begun.

What the assistant reads of the song is sent to the company that runs it, as everything is that you write to it.

## Which files it may touch

You can open and save anything anywhere, in the window and on the command line. Only the tools keep to some folders there too:
`sample_load` takes sounds from the folder of the script, or the one you are in, and from that of the song; `render` writes, and
`measure` reads a file, below the song's folder or in the one that `--renders` names. An assistant works behind a fence. It
holds for every call that comes in through `hum mcp`, no call can take it down, and links and `..` in a name are
followed before Hum looks at which side of it a file is.

**It reads sound files** only from

- the folder of the open song's sounds (`samples` beside a `song.hum`, `NAME-samples` beside a `NAME.hum`) and the folder
  `renders` beside it,
- the folders you last used on the files screen, whatever for, with those inside them, but without anything whose name
  begins with a dot. The settings file (`~/.config/hum/settings`) lists them, a line `folder = ...` for each; take out
  the lines you do not want, while Hum is closed.

Other files beside the song are closed to it, and so is the folder you started Hum in. If `samples`, `NAME-samples` or
`renders` is itself a link to another place, it is closed as well. With "raw" the assistant can load any kind of file from
the open folders as sound, a text as well, and so learn what is in it. If you save a song in your home folder, that is one
of the folders you used: better give your songs a folder of their own.

**It writes** only

- the sounds and renders of the open song, into the two folders named above; the sounds of a song that has no file yet wait
  in a folder of Hum's own under `~/.cache/hum` until it is saved,
- songs: the open one into its own file, or under a new name into the folder of the song that you yourself opened or
  saved last, or into Hum's folder for songs, `~/.local/share/hum/songs` (made when it is first needed). That is also
  where a song goes that has no file yet, and its renders into `renders` there.

The copy of your song that is put aside before it opens another one is written by Hum, to `~/.local/share/hum/rescued`. It
cannot open songs there. A sound that it may not read, such as one that you took from elsewhere in the window of Layers and
had not saved with the song yet, is not copied along: the copy names it where it is, and does not play it. The file itself is
untouched: Alt+R on the samples screen loads it again, or the window of Layers if only Layers plays it.

It never writes over the file of another song, nor saves a song where a folder for its sounds or renders is there already
that is not the song's. It opens songs from the same places as it saves them in, and only if all the sounds that a song
names lie with it or in the folders you last used. If you opened the song through a link to a file in another folder, you
can save it there and the assistant cannot; it can save it under another name. When it is refused, it is told where it may
go instead; the rest you can do for it by hand.

Pads and Scratch read their sound files themselves, wherever those lie. An assistant opens a song with such a machine only
if the files it names lie in the places above too. If you open one, or load a sound in the plugin's own window, it plays as
always, and the assistant can measure and render what it plays, but not read the file.

A sound file from elsewhere that you load yourself in the window of Layers is copied into the song's folder when you save
the song. From then on the assistant may read it, like every other sound of the song.

What it can see is not fenced: a picture of the files screen shows the names of the files that are listed there.

Four rules hold for everybody, you included:

- A song never reaches for sounds outside its own folder and the folders you use. It is followed only to its `samples` (or
  `NAME-samples`) and its `renders`, and into the folders you last used on the files screen, but there to nothing whose
  name begins with a dot. If it names another file, for a sample or in Layers, Hum does not read, play or copy it. It
  lists the files when the song opens, and you load them yourself if you want them: Alt+R on the samples screen (F3)
  takes a file for a silent sample, and the Layers machines that played it follow. A file that only the sampler, Layers,
  names is loaded again in the sampler's own window. A song that you save in Hum has its sounds with it, but for those of Pads
  and Scratch, so nothing is asked of you. An earlier Hum did not copy a sound that lay beside the song file and not in its
  samples folder: that one is read, and copied by your next save, only if the folder is one you used. To open the song on the
  files screen makes it one; after `hum SONG` alone the sound may be among those that were not read.
- A folder for samples or renders that is itself a link to another place, say on another disk, is not followed, for you
  either, unless the place it leads to is a folder you used.
- A song never brings a plugin along. Hum loads plugins only from the usual plugin folders and from those you named (on
  the setup screen, with `--plugins` or in `HUM_PLUGINS`). If a song names a plugin file elsewhere, Hum looks for that
  plugin in your folders; if it is not there, the machine stays silent and keeps its settings.
- Hum reads only ordinary files as songs and sounds, no devices and no pipes, and a render is never written over a file
  that is a sound of the song.

What Hum cannot judge: a plugin made by somebody else may read files that its saved state in a song names, whoever opens
the song, and Hum does not know which.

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
