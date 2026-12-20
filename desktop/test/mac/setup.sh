#!/bin/bash
# Prepares one of GitHub's throwaway Mac computers for e2e.sh. Never run this on your own Mac: it edits the privacy database.
# usage: setup.sh audio | allow
set -u
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "Only for GitHub's computers."; exit 1; }
id=app.whisperlm.preview
user_db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
system_db="/Library/Application Support/com.apple.TCC/TCC.db"
case $1 in
audio)
  csrutil status
  brew install --cask blackhole-2ch
  brew install switchaudio-osx
  sudo killall coreaudiod; sleep 4
  SwitchAudioSource -a
  SwitchAudioSource -t output -s "BlackHole 2ch"; SwitchAudioSource -t input -s "BlackHole 2ch"
  SwitchAudioSource -t system -s "BlackHole 2ch"
  osascript -e 'set volume output volume 100' -e 'set volume input volume 100'
  # The test itself may talk to TextEdit, like it already may to System Events.
  for db in "$user_db" "$system_db"; do
    sudo sqlite3 "$db" "CREATE TEMP TABLE t AS SELECT * FROM access WHERE service='kTCCServiceAppleEvents' AND indirect_object_identifier='com.apple.systemevents'; UPDATE t SET indirect_object_identifier='com.apple.TextEdit', indirect_object_code_identity=NULL; INSERT OR REPLACE INTO access SELECT * FROM t;"
  done
  ;;
allow)
  for service in Microphone Accessibility ScreenCapture PostEvent ListenEvent; do
    for db in "$user_db" "$system_db"; do
      sudo sqlite3 "$db" "INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,indirect_object_identifier,flags) VALUES ('kTCCService$service','$id',0,2,3,1,'UNUSED',0);"
    done
  done
  sudo killall tccd || true
  ;;
esac
