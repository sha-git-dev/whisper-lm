#!/bin/bash
# Uses the finished Mac app the way a person would, on GitHub's Mac computers. Needs BlackHole as speaker and microphone.
# usage: e2e.sh <folder with the .dmg> <output folder>
set -u
dmg=$1; out=$2; app="/Applications/WhisperLM Preview.app"; here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"; bad=0
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }          # limit <seconds> <command…>
osascript() { limit 12 /usr/bin/osascript "$@"; }
step() { echo "-- $1 ($SECONDS s)"; }
say_result() { echo "[$1] $2 ($SECONDS s)" | tee -a "$out/results.txt"; [ "$1" = FAIL ] && bad=1; return 0; }
check() { if eval "$2"; then say_result ok "$1"; else say_result FAIL "$1"; fi; }
shot() { step "picture $1"; limit 20 screencapture -x "$out/$1.png" || true; }
front() { osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null; }
text() { osascript -e 'tell application "TextEdit" to get text of document 1' 2>/dev/null; }
wait_text() { for _ in $(seq 1 "$2"); do text | grep -qi "$1" && return 0; sleep 1; done; return 1; }
size() { swift - <<'S'
import CoreGraphics
let b = CGDisplayBounds(CGMainDisplayID()); print(Int(b.width), Int(b.height))
S
}

SECONDS=0
swiftc -O "$here/poke.swift" -o "$out/poke"

# ---- install from the download
mnt=$(hdiutil attach -nobrowse "$dmg"/*.dmg | grep -o '/Volumes/.*'); ls -la "$mnt"
cp -R "$mnt/WhisperLM Preview.app" /Applications/; hdiutil detach "$mnt" >/dev/null
ls -la "$app/Contents/MacOS"
for f in "$app/Contents/MacOS/"*; do echo "$(basename "$f"): $(lipo -archs "$f") $(vtool -show-build "$f" | grep minos)"; done | tee "$out/programs.txt"

# ---- first start, nothing allowed yet
open "$app"; sleep 12; shot 0-first-start
pkill -f "MacOS/whisperlm-desktop"; sleep 2
"$here/setup.sh" allow
data="$HOME/Library/Application Support/app.whisperlm.preview"; mkdir -p "$data"
curl -fsSL -o "$data/ggml-tiny.bin" https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin
curl -fsSL -o "$out/story.gguf" https://huggingface.co/ggml-org/models/resolve/main/tinyllamas/stories260K.gguf
helper="$app/Contents/MacOS/whisperlm-mac"
check "the signature is valid" 'codesign --verify --deep --strict "$app"'
codesign -dv --entitlements - "$app" > "$out/signature.txt" 2>&1

# ---- helper
limit 60 say -o "$out/line.aiff" "Good morning. The launch is on Thursday, and Daniel will sign the contract."
check "reads an audio file" 'limit 60 "$helper" decode "$out/line.aiff" "$out/line.wav" && [ $(stat -f%z "$out/line.wav") -gt 60000 ]'
limit 30 afconvert -f m4af -d aac "$out/line.aiff" "$out/line.m4a"
check "reads an m4a file" 'limit 60 "$helper" decode "$out/line.m4a" "$out/line2.wav" && [ $(stat -f%z "$out/line2.wav") -gt 60000 ]'
limit 30 "$helper" list previews > "$out/targets.json" 2> "$out/targets.err"
check "lists the screen with a preview" 'grep -q "\"kind\":\"screen\"" "$out/targets.json" && grep -q "data:image" "$out/targets.json"'
mkfifo "$out/stop"
limit 40 "$helper" record screen:0 audio "$out/film.mp4" < "$out/stop" > "$out/system.raw" 2> "$out/record.err" & recorder=$!
exec 9> "$out/stop"; sleep 2; limit 20 afplay "$out/line.aiff"; sleep 1; echo q >&9; exec 9>&-; wait $recorder; echo "recorder ended with $?"
check "films the screen" '[ $(stat -f%z "$out/film.mp4") -gt 5000 ]'
check "hears the Mac's own sound" 'python3 "$here/loud.py" "$out/system.raw"'
check "joins video and sound" 'limit 60 "$helper" mux "$out/film.mp4" "$out/line.wav" "$out/joined.mp4" && mdls "$out/joined.mp4" >/dev/null && [ $(stat -f%z "$out/joined.mp4") -gt 8000 ]'
avmediainfo "$out/joined.mp4" > "$out/joined.txt" 2>&1

# ---- text engine
"$app/Contents/MacOS/llama-server" -m "$out/story.gguf" --port 8199 > "$out/llama.txt" 2>&1 & llama=$!
for _ in $(seq 1 30); do curl -fs http://127.0.0.1:8199/health >/dev/null && break; sleep 1; done
check "the text engine writes" 'curl -fs http://127.0.0.1:8199/completion -d "{\"prompt\":\"Once upon a time\",\"n_predict\":12}" | grep -q "\"content\":\"[^\"]"'
kill $llama; rm -f "$out/story.gguf"

# ---- the app
open -a TextEdit; sleep 3
osascript -e 'tell application "TextEdit" to make new document' -e 'tell application "TextEdit" to activate'
open -g "$app"; sleep 12
shot 1-started
check "the app runs" 'pgrep -f "whisperlm-desktop" >/dev/null'
osascript -e 'tell application "TextEdit" to activate'; sleep 1
"$out/poke" hold 6 & sleep 0.7; limit 20 afplay "$out/line.aiff"; wait $!
sleep 0.5; shot 2-after-hold
check "holding Control + Command types what was said" 'wait_text thursday 60'
text > "$out/typed.txt"; cat "$out/typed.txt"
shot 3-typed

osascript -e 'tell application "TextEdit" to set text of document 1 to ""'
read -r w h < <(limit 60 bash -c "$(declare -f size); size")
y=$(osascript -e 'tell application "Finder" to get bounds of window of desktop' | awk -F', ' '{print $4}')
bar=$(osascript -e 'tell application "System Events" to tell (first process whose name contains "whisperlm") to get position of window "WhisperLM Dock"' 2>/dev/null)
echo "screen $w $h, desktop bottom $y, bar $bar" | tee "$out/places.txt"
bx=$(echo "$bar" | awk -F', ' '{print $1 + 150}'); by=$(echo "$bar" | awk -F', ' '{print $2 + 79}')
"$out/poke" move "$bx" "$by"; sleep 1; shot 4-bar-hover
"$out/poke" click "$((bx - 18))" "$by"; sleep 1.2
check "clicking the bar leaves TextEdit in front" '[ "$(front)" = TextEdit ]'
shot 5-bar-listening
limit 20 afplay "$out/line.aiff"; sleep 0.5
"$out/poke" click "$bx" "$by"
check "dictating with the bar types too" 'wait_text thursday 60'
shot 6-bar-typed

osascript -e 'tell application "System Events" to set frontmost of (first process whose name contains "whisperlm") to true'; sleep 2
shot 7-window
kill "$(pgrep -f whisperlm-desktop | head -1)"; sleep 2
check "nothing keeps running after quitting" '! pgrep -f "llama-server|whisperlm-mac" >/dev/null'
# ---- a dictation that can't work: the speech model is damaged
head -c 77691713 /dev/zero > "$data/ggml-tiny.bin"
osascript -e 'tell application "TextEdit" to set text of document 1 to ""'
open -g "$app"; sleep 8
osascript -e 'tell application "TextEdit" to activate'; sleep 1
"$out/poke" hold 4 & sleep 0.7; limit 20 afplay "$out/line.aiff"; wait $!
sleep 1.5; shot 8-something-went-wrong
pkill -f "MacOS/whisperlm-desktop"

log show --last 15m --predicate 'process CONTAINS "whisperlm"' --style compact 2>/dev/null | tail -400 > "$out/log.txt"
cp ~/Library/Logs/DiagnosticReports/*hisper* "$out/" 2>/dev/null
rm -f "$out"/*.raw "$out/stop" "$out/poke"
exit $bad
