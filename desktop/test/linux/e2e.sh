#!/bin/bash
# Uses the finished Linux app the way a person would, on a desktop without a real screen.
# usage: e2e.sh <folder with the packages> <output folder>
set -u
bundle=$(cd "$1" && pwd); mkdir -p "$2"; out=$(cd "$2" && pwd); bad=0
say_result() { echo "[$1] $2 ($SECONDS s)" | tee -a "$out/results.txt"; [ "$1" = FAIL ] && bad=1; return 0; }
check() { if eval "$2"; then say_result ok "$1"; else say_result FAIL "$1"; fi; }
shot() { echo "-- picture $1 ($SECONDS s)"; timeout 20 import -window root "$out/$1.png" || true; }
editor() { xdotool search --onlyvisible --class mousepad windowactivate --sync 2>/dev/null; sleep 0.2; }
text() { editor; echo nothing | timeout 2 xclip -i -selection clipboard >/dev/null 2>&1; xdotool key ctrl+a; xdotool key ctrl+c; sleep 0.3; timeout 3 xclip -o -selection clipboard 2>/dev/null; }
wait_text() { for _ in $(seq 1 "$2"); do text | grep -qi "$1" && return 0; sleep 1; done; return 1; }
clear_text() { editor; xdotool key ctrl+a; xdotool key BackSpace; sleep 0.3; text | grep -qi country && say_result FAIL "the editor is empty again"; }
hold() { xdotool keydown ctrl keydown super; sleep "$1"; xdotool keyup super keyup ctrl; }
front() { xprop -id "$(xdotool getactivewindow)" WM_CLASS; }

# ---- a desktop with a screen, a window manager, see-through windows and sound
export DISPLAY=:77 XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1; unset WAYLAND_DISPLAY
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/tmp/run-$USER}; mkdir -p "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
Xvfb :77 -screen 0 1440x900x24 >/dev/null 2>&1 & sleep 2
eval "$(dbus-launch --sh-syntax)"
openbox >/dev/null 2>&1 & sleep 1
picom --backend xrender >/dev/null 2>&1 &
xsetroot -solid '#31465e'
pulseaudio --start --exit-idle-time=-1; sleep 1
pactl load-module module-null-sink sink_name=room >/dev/null
pactl set-default-sink room; pactl set-default-source room.monitor
printf 'pcm.!default pulse\nctl.!default pulse\n' > ~/.asoundrc
curl -fsSL -o "$out/line.wav" https://raw.githubusercontent.com/ggml-org/whisper.cpp/master/samples/jfk.wav

# ---- install the package
check "the package installs" 'sudo apt-get install -y "$bundle"/deb/*.deb > "$out/install.txt" 2>&1'
app=$(dpkg -L "$(dpkg-deb -f "$bundle"/deb/*.deb Package)" | grep -m1 'bin/whisperlm'); engine=$(dirname "$app")/llama-server
echo "app: $app"; ldd "$app" | grep "not found"
curl -fsSL -o "$out/story.gguf" https://huggingface.co/ggml-org/models/resolve/main/tinyllamas/stories260K.gguf
"$engine" -m "$out/story.gguf" --port 8199 > "$out/llama.txt" 2>&1 & llama=$!
for _ in $(seq 1 30); do curl -fs http://127.0.0.1:8199/health >/dev/null && break; sleep 1; done
check "the text engine writes" 'curl -fs http://127.0.0.1:8199/completion -d "{\"prompt\":\"Once upon a time\",\"n_predict\":12}" | grep -q "\"content\":\"[^\"]"'
kill $llama; rm -f "$out/story.gguf"

# ---- first start
"$app" > "$out/app.txt" 2>&1 & sleep 8; shot 0-first-start
pkill -f "$app"; sleep 2
data="$HOME/.local/share/app.whisperlm.preview"; mkdir -p "$data"
curl -fsSL -o "$data/ggml-tiny.bin" https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin

"$app" >> "$out/app.txt" 2>&1 & sleep 8; shot 1-started
check "the app runs" 'pgrep -f "$app" >/dev/null'
mousepad >/dev/null 2>&1 & sleep 3
xdotool search --onlyvisible --class mousepad windowsize 700 420 windowmove 60 80 windowactivate --sync
paplay "$out/line.wav" & hold 11.5; sleep 0.4; shot 2-after-hold
check "holding Ctrl + Super types what was said" 'wait_text country 45'
text > "$out/typed.txt"; cat "$out/typed.txt"; echo; shot 3-typed

# ---- the floating bar
xwininfo -root -tree | grep -i whisper > "$out/windows.txt"; cat "$out/windows.txt"
clear_text
eval "$(xdotool search --name '^WhisperLM Dock$' getwindowgeometry --shell 2>/dev/null | grep -E '^(X|Y|WIDTH|HEIGHT)=')"
echo "bar at ${X:-?} ${Y:-?}, ${WIDTH:-?} x ${HEIGHT:-?}" | tee "$out/places.txt"
bx=$((${X:-570} + 150)); by=$((${Y:-796} + 79))
xdotool mousemove $((bx + 3)) "$by"; sleep 0.1; xdotool mousemove "$bx" "$by"; sleep 1; shot 4-bar-hover
xdotool mousemove $((bx - 18)) "$by"; sleep 0.4; xdotool click 1; sleep 1
check "clicking the bar leaves the editor in front" 'front | grep -qi mousepad'
shot 5-bar-listening
paplay "$out/line.wav"; sleep 0.4; xdotool mousemove "$bx" "$by"; sleep 0.2; xdotool click 1
check "dictating with the bar types too" 'wait_text country 45'
shot 6-bar-typed

# ---- meetings: the window list, the computer's own sound and filming one app
(while :; do paplay "$out/line.wav"; done) & meeting=$!
check "lists windows, hears the computer and films one app" '(cd "$(dirname "$0")/../../src-tauri" && cargo test --locked --target x86_64-unknown-linux-gnu real_desktop -- --ignored --nocapture) > "$out/meeting.txt" 2>&1'
grep -E "picture|sound|film|panicked" "$out/meeting.txt"; kill $meeting; pkill paplay

# ---- a second start only talks to the first one
clear_text
timeout 10 "$app" --toggle; sleep 1; paplay "$out/line.wav"; timeout 10 "$app" --toggle
check "the --toggle command dictates" 'wait_text country 45'
timeout 10 "$app"; sleep 2; shot 7-window
check "only one copy runs" '[ "$(pgrep -xc "$(basename "$app" | cut -c1-15)")" = 1 ]'

# ---- a dictation that can't work: the speech model is damaged
pkill -f "$app"; sleep 2
check "nothing keeps running after quitting" '! pgrep -f "llama-server|parec" >/dev/null'
head -c 77691713 /dev/zero > "$data/ggml-tiny.bin"
"$app" >> "$out/app.txt" 2>&1 & sleep 7
xdotool search --onlyvisible --class mousepad windowactivate --sync
paplay "$out/line.wav" & hold 4; sleep 1.5; shot 8-something-went-wrong
pkill -f "$app"; sleep 1

# ---- the other package
chmod +x "$bundle"/appimage/*.AppImage
APPIMAGE_EXTRACT_AND_RUN=1 "$bundle"/appimage/*.AppImage > "$out/appimage.txt" 2>&1 & sleep 12; shot 9-appimage
check "the AppImage starts" 'xdotool search --name "^WhisperLM Preview$" >/dev/null'
pkill -f whisperlm
exit $bad
