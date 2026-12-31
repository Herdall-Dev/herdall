#!/bin/sh
# Devin runs this for every hook, with the name of the event as its argument and the event on stdin.
# The first one installs Herdall in the background. Until that is done the events wait in the folder
# where its daemon looks first (src/cloud/start.rs).
#
# It always ends with 0 and prints nothing: the exit code 2 would block what Devin does.
h=$HOME/.herdall
bin=$h/bin/herdall
queue=$h/cloud-waiting
# Only the daemon of a user's own computer writes relay.json.
[ -n "$HOME" ] && [ -n "$HERDALL_CLOUD_LINK" ] && [ ! -e "$h/relay.json" ] || exit 0
umask 077

if [ "$1" = --install ]; then
  # After a question no hook comes until the user looks, so one failed download must not be the end.
  for pause in 0 5 15 30 60 120 120; do
    sleep "$pause"
    touch -c "$h/installing"
    curl -fsSL --connect-timeout 10 --max-time 60 \
      https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh
    [ -x "$bin" ] && exec "$bin" daemon --foreground --cloud --port 0
  done
  exit 0
fi

# Without a repository, or with several, Devin names the folder that holds them all.
project=$DEVIN_PROJECT_DIR
if [ "$project" = "$HOME/repos" ]; then
  project=
  for git in "$HOME"/repos/*/.git; do
    [ -e "$git" ] || continue
    [ -z "$project" ] || { project=; break; }
    project=${git%/.git}
  done
fi
export CLAUDE_PROJECT_DIR="$project"

event=$(cat)
[ -n "$event" ] && mkdir -p "$queue" || exit 0
emit() {
  printf '%s' "$event" | "$bin" emit --agent devin --event "$1"
}
if [ -x "$bin" ]; then
  emit "$1"
  exit 0
fi

# The last events say how the session stands, so the oldest one makes room. The daemon takes 64.
[ "$(ls "$queue" | wc -l)" -lt 60 ] || rm "$queue/$(ls "$queue" | head -n 1)"
now=$(date +%s%N)
case $now in *[!0-9]*) now=$(date +%s)000000000 ;; esac
case $project in *[\"\\]*) project= ;; esac
file=0$now-$$
printf '{"op":"hook","agent":"devin","event_hint":"%s","received_at_ms":%s,"env_hints":{"project_root_hint":"%s"},"payload":%s}\n' \
  "$1" "${now%??????}" "$project" "$event" >"$queue/.$file" && mv "$queue/.$file" "$queue/$file"
# Herdall came meanwhile, and its daemon may have looked already. Whoever removes the file delivers it.
if [ -x "$bin" ]; then
  rm "$queue/$file" && emit "$1"
  exit 0
fi

# One installs. A later hook tries again when that one is gone.
[ -n "$(find "$h/installing" -maxdepth 0 -mmin +2)" ] && rmdir "$h/installing"
mkdir "$h/installing" || exit 0
$(command -v setsid) nohup sh "$0" --install </dev/null >/dev/null 2>&1 &
exit 0
