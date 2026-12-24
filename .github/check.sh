#!/usr/bin/env bash
# Runs one check and, if it fails, shows its last lines as an annotation on the commit.
name=$1; shift
log=$(mktemp)
echo "::group::$name"
"$@" 2>&1 | tee "$log"
code=${PIPESTATUS[0]}
echo "::endgroup::"
if [ "$code" -ne 0 ]; then
  text=$( (grep -aE '^error|panicked|FAILED|^not ok|AssertionError' -A6 "$log" | head -40; echo '--- end of log'; tail -n 25 "$log") | cut -c1-400 | sed 's/%/%25/g' | sed ':a;N;$!ba;s/\r//g;s/\n/%0A/g')
  echo "::error title=$name failed::$text"
fi
exit "$code"
