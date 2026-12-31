#!/bin/sh
# Builds the demo songs from their scripts, so that Hum can open them and one can listen to them.
#
#   scripts/songs.sh                    # every script in songs/scripts
#   scripts/songs.sh corner-table       # only the songs named
#   JOBS=2 HUM=/some/hum CLAP_DIR=/some/dir scripts/songs.sh
#   KEEP_SOUND=yes scripts/songs.sh     # leaves songs/hum/NAME/renders/NAME.wav where it is
#
# For each song: songs/hum/NAME (the folder with song.hum, which Hum opens) and songs/mp3/NAME.mp3. The sound file
# that the script renders is turned into the MP3 and removed. Needs hum, the plugins and ffmpeg.
set -eu
cd "$(dirname "$0")/.."
: "${HUM:=hum}"
: "${JOBS:=4}"
: "${CLAP_DIR:=}"
: "${KEEP_SOUND:=no}"

if [ $# -eq 0 ]; then
    for script in songs/scripts/*.hum.txt; do
        set -- "$@" "$(basename "$script" .hum.txt)"
    done
fi
mkdir -p songs/hum songs/mp3
here=$(pwd)

one() {
    name=$1
    log=songs/hum/$name.log
    set -- run "songs/scripts/$name.hum.txt" --save "songs/hum/$name"
    [ -n "$CLAP_DIR" ] && set -- "$@" --plugins "$CLAP_DIR"
    if ! "$HUM" "$@" > "$log" 2>&1; then
        echo "$name: failed, see $log"
        return 1
    fi
    sound=songs/hum/$name/renders/$name.wav
    if ! ffmpeg -v error -y -i "$sound" -codec:a libmp3lame -q:a 0 "songs/mp3/$name.mp3"; then
        echo "$name: built, but no MP3 made of $sound"
        return 1
    fi
    # The saved song names files of this computer: where each plugin is installed, and its own folder in front of
    # its samples. Hum finds both without that (a plugin by its id, a sample in the song's folder), so it is taken
    # out, and the song is the same wherever it was built.
    sed -i -e 's#"path": "[^"]*\.clap"#"path": ""#g' -e "s#$here/songs/hum/$name/##g" "songs/hum/$name/song.hum"
    if [ "$KEEP_SOUND" != yes ]; then
        rm "$sound"
        rmdir "songs/hum/$name/renders" 2> /dev/null || true
    fi
    rm "$log"
    echo "$name: built"
}

failed=0
running=0
for name in "$@"; do
    if [ ! -f "songs/scripts/$name.hum.txt" ]; then
        echo "$name: no script songs/scripts/$name.hum.txt" >&2
        failed=1
        continue
    fi
    one "$name" &
    running=$((running + 1))
    if [ "$running" -ge "$JOBS" ]; then
        wait
        running=0
    fi
done
wait
# A song that went wrong has left its log.
for name in "$@"; do
    if [ -f "songs/hum/$name.log" ]; then
        failed=1
    fi
done
exit $failed
