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

What the computer needs when it runs: an X11 display, OpenGL, and ALSA for sound (`libasound.so.2`). They are
opened when they are needed; nothing but the C library is linked, so the same package serves every
distribution with glibc 2.28 or later on x86_64 and aarch64, and 2.35 or later on riscv64.

For x86_64 and aarch64 the same comes as one file, Hum-VERSION-ARCH.AppImage: make it executable and start it.
It brings the plugins along for Hum itself; other hosts need them in ~/.clap as above.

The demo songs, the manual and the source are in the repository.
