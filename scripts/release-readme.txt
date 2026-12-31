sound_tools: Hum, a modular tracker, and its CLAP plugins
https://github.com/s-dsds/sound_tools

In this folder:

  bin/hum        the program
  clap/*.clap    the plugins; they work in any host that loads CLAP plugins

To install for yourself:

  mkdir -p ~/.local/bin ~/.clap
  cp bin/hum ~/.local/bin/
  cp clap/*.clap ~/.clap/

Then `hum` opens the window and `hum --help` lists the other commands. Or leave everything where it is and start
`bin/hum --plugins clap`.

What the computer needs when it runs: an X11 display, OpenGL, and ALSA for sound (`libasound.so.2`). They
are opened when they are needed; nothing but the C library is linked. A package built on an older distribution also
runs on newer ones, not the other way round.

The demo songs, the manual and the source are in the repository.
