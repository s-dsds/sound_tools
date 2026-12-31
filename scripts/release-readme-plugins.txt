sound_tools: CLAP plugins
https://github.com/s-dsds/sound_tools

In the folder clap are the plugins, for any host that loads CLAP plugins. Hum, the tracker they were made along
with, runs on Linux only so far and is not in this package.

Windows: copy clap\*.clap to
  %LOCALAPPDATA%\Programs\Common\CLAP           for yourself, or
  C:\Program Files\Common Files\CLAP            for everybody

macOS: copy clap/*.clap to
  ~/Library/Audio/Plug-Ins/CLAP                 for yourself, or
  /Library/Audio/Plug-Ins/CLAP                  for everybody
Each is one file for Apple and Intel processors. They are not notarized by Apple, so a Mac puts what was downloaded
with a browser in quarantine and hosts do not find them. This lets them out:
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP

A word of warning: these builds are made and loaded by a machine on each system, which lists what is in every file.
Nobody has opened one in a host on Windows or macOS yet. Tell us what happens.

The manual of each plugin and the source are in the repository.
