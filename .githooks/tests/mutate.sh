#!/usr/bin/env bash
#
# Mutation testing for .githooks/commit-msg.
#
# Shell has no standard mutation tool, so the mutants are listed here by hand:
# each one replaces a piece of the hook that occurs exactly once with a broken
# version, and the test suite must fail against every mutated copy. A mutant
# whose text no longer occurs in the hook is reported as stale, so a change to
# the hook cannot quietly retire one.
#
# Usage: .githooks/tests/mutate.sh
# Exit status: 0 when every mutant is killed, 1 otherwise.

set -euo pipefail
export LC_ALL=C.UTF-8

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
hook=${here}/../commit-msg
suite=${here}/commit-msg.test.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

original=$(<"${hook}")
finds=()
replaces=()

add() {
  finds+=("$1")
  replaces+=("$2")
}

# add_removals <text> <list> <separator>: one mutant per item of <list>, a
# piece of <text>, with that item taken out.
add_removals() {
  local text=$1 list=$2 sep=$3 item kept
  local -a items
  IFS=${sep} read -ra items <<<"${list}"
  for item in "${items[@]}"; do
    kept=${sep}${list}${sep}
    kept=${kept/"${sep}${item}${sep}"/${sep}}
    kept=${kept#"${sep}"}
    kept=${kept%"${sep}"}
    add "${text}" "${text/"${list}"/"${kept}"}"
  done
}

add_removals 'readonly TYPES=(feat fix refactor perf test docs style build ci chore)' \
  'feat fix refactor perf test docs style build ci chore' ' '
add_removals "readonly GIT_GENERATED='^(Merge |Revert \"|fixup! |squash! )'" \
  'Merge |Revert "|fixup! |squash! ' '|'
add_removals "readonly AI_NAMES='claude|anthropic|openai|chatgpt|gpt|copilot|gemini|codex|llm'" \
  'claude|anthropic|openai|chatgpt|gpt|copilot|gemini|codex|llm' '|'
add_removals "'^((assisted|generated|written|created|made)-" \
  'assisted|generated|written|created|made' '|'
add_removals '"(generated|created|written|produced|authored|made)[[:space:]]+' \
  'generated|created|written|produced|authored|made' '|'
add_removals '[[:space:]]+(with|by|using)[[:space:]]+' 'with|by|using' '|'
add_removals "readonly AI_LINK='claude\\.com/claude-code|claude\\.ai/code'" \
  'claude\.com/claude-code|claude\.ai/code' '|'

# The rest, one block each: the text to find, then what replaces it. Blocks are
# read line by line into arrays, so empty lines (an empty replacement) survive.
IFS= read -r -d '' spec <<'MUTANTS' || true
==== find
export LC_ALL=C.UTF-8
---- replace
export LC_ALL=C
==== find
readonly MAX_SUBJECT=72
---- replace
readonly MAX_SUBJECT=73
==== find
readonly MAX_SUBJECT=72
---- replace
readonly MAX_SUBJECT=71
==== find
readonly MAX_BODY_LINE=72
---- replace
readonly MAX_BODY_LINE=73
==== find
readonly MAX_BODY_LINE=72
---- replace
readonly MAX_BODY_LINE=71
==== find
'^([A-Za-z]+)(
---- replace
'^([a-z]+)(
==== find
(\(([^()]*)\))?
---- replace
(\(([^()]+)\))?
==== find
(!)?:(.*)$'
---- replace
:(.*)$'
==== find
'^[a-z0-9]+(-[a-z0-9]+)*$'
---- replace
'^[a-z0-9-]+$'
==== find
'^[a-z0-9]+(-[a-z0-9]+)*$'
---- replace
'^[a-z]+(-[a-z0-9]+)*$'
==== find
'^[a-z0-9]+(-[a-z0-9]+)*$'
---- replace
'^[A-Za-z0-9]+(-[a-z0-9]+)*$'
==== find
'^[a-z0-9]+(-[a-z0-9]+)*$'
---- replace
'^[a-z0-9]+(-[a-z0-9]+)*'
==== find
'^[a-z0-9]+(-[a-z0-9]+)*$'
---- replace
'[a-z0-9]+(-[a-z0-9]+)*$'
==== find
'^BREAKING[ -]CHANGE: [^[:space:]]'
---- replace
'^BREAKING CHANGE: [^[:space:]]'
==== find
'^BREAKING[ -]CHANGE: [^[:space:]]'
---- replace
'^BREAKING[ -]CHANGE:'
==== find
readonly TRAILER='^[A-Za-z][A-Za-z0-9-]*: '
---- replace
readonly TRAILER='^$'
==== find
"(^|[^a-z0-9])(${AI_NAMES})([^a-z0-9]|$)"
---- replace
"(${AI_NAMES})([^a-z0-9]|$)"
==== find
"(^|[^a-z0-9])(${AI_NAMES})([^a-z0-9]|$)"
---- replace
"(^|[^a-z0-9])(${AI_NAMES})"
==== find
-(by|with)|
---- replace
-(by)|
==== find
-(by|with)|
---- replace
-(with)|
==== find
|ai-[a-z-]+)$'
---- replace
)$'
==== find
[[:space:]]+\[?(an?
---- replace
[[:space:]]+(an?
==== find
(an?[[:space:]]+)?
---- replace

==== find
(an?[[:space:]]+)?
---- replace
(an[[:space:]]+)?
==== find
(ai|${AI_NAMES})([^a-z0-9]|$)"
---- replace
(${AI_NAMES})([^a-z0-9]|$)"
==== find
(ai|${AI_NAMES})([^a-z0-9]|$)"
---- replace
(ai|${AI_NAMES})"
==== find
readonly ROBOT=$'\U1F916'
---- replace
readonly ROBOT=$'\U1F917'
==== find
while IFS= read -r line || [[ -n ${line} ]]; do
---- replace
while IFS= read -r line; do
==== find
>8 ------------------------' ]]; then
      break
---- replace
>8 ------------------------' ]]; then
      continue
==== find
if [[ ${line} == '#'* ]]; then
---- replace
if false; then
==== find
    lines+=("${line%"${line##*[![:space:]]}"}")
---- replace
    lines+=("${line}")
==== find
[[ -z ${lines[0]} ]]
---- replace
false
==== find
    lower=${line,,}
---- replace
    lower=${line}
==== find
^([a-z][a-z0-9-]*):[[:space:]]*(.*)$
---- replace
^([a-z][a-z0-9-]*): (.*)$
==== find
if [[ ${key} =~ ${AI_TRAILER_KEY} ]] ||
---- replace
if false ||
==== find
[[ ${key} == *-by || ${key} == *-with ]]
---- replace
[[ ${key} == *-by ]]
==== find
[[ ${key} == *-by || ${key} == *-with ]]
---- replace
[[ ${key} == *-with ]]
==== find
[[ ${key} == *-by || ${key} == *-with ]]
---- replace
true
==== find
&& [[ ${value} =~ ${AI_WORD} ]]; }
---- replace
&& true; }
==== find
if [[ ${lower} =~ ${AI_PHRASE} ]]; then
---- replace
if false; then
==== find
if [[ ${lower} =~ ${AI_LINK} ]]; then
---- replace
if false; then
==== find
if [[ ${line} == *"${ROBOT}"* ]]; then
---- replace
if false; then
==== find
      known=yes
---- replace
      known=no
==== find
known=no candidate
---- replace
known=yes candidate
==== find
[[ ${type} == "${candidate}" ]]
---- replace
[[ ${type} != "${candidate}" ]]
==== find
((${#subject} > MAX_SUBJECT))
---- replace
((${#subject} >= MAX_SUBJECT))
==== find
<summary>"
    return
---- replace
<summary>"
==== find
if [[ ${known} == no ]]; then
---- replace
if [[ ${known} == yes ]]; then
==== find
breaking=${BASH_REMATCH[4]}
---- replace
breaking=''
==== find
[[ -n ${has_scope} && ! ${scope} =~ ${SCOPE_SHAPE} ]]
---- replace
[[ ! ${scope} =~ ${SCOPE_SHAPE} ]]
==== find
^\ [^[:space:]]
---- replace
^\
==== find
one space and the summary"
    return
---- replace
one space and the summary"
==== find
summary=${rest:1}
---- replace
summary=${rest}
==== find
if [[ ${summary} == [[:upper:]]* ]]; then
---- replace
if false; then
==== find
if [[ ${summary} == *. ]]; then
---- replace
if false; then
==== find
((${#lines[@]} > 1)) && [[ -n ${lines[1]} ]]
---- replace
((${#lines[@]} > 2)) && [[ -n ${lines[1]} ]]
==== find
((${#lines[@]} > 1)) && [[ -n ${lines[1]} ]]
---- replace
((${#lines[@]} > 1))
==== find
for ((i = 1; i < ${#lines[@]}; i++)); do
---- replace
for ((i = 2; i < ${#lines[@]}; i++)); do
==== find
if [[ ${line} =~ ${BREAKING_FOOTER} ]]; then
---- replace
if false; then
==== find
((${#line} > MAX_BODY_LINE))
---- replace
((${#line} >= MAX_BODY_LINE))
==== find
[[ ${line} == *' '* ]] &&
---- replace
true &&
==== find
[[ ! ${line} =~ ${TRAILER} && ! ${line} =~ ${BREAKING_FOOTER} ]]
---- replace
[[ ! ${line} =~ ${BREAKING_FOOTER} ]]
==== find
[[ ! ${line} =~ ${TRAILER} && ! ${line} =~ ${BREAKING_FOOTER} ]]
---- replace
[[ ! ${line} =~ ${TRAILER} ]]
==== find
if [[ -n ${breaking} && -z ${has_footer} ]]; then
---- replace
if false; then
==== find
if [[ -z ${breaking} && -n ${has_footer} ]]; then
---- replace
if false; then
==== find
if (($# != 1)); then
---- replace
if (($# < 1)); then
==== find
if (($# != 1)); then
---- replace
if (($# > 1)); then
==== find
    exit 2
---- replace
    exit 1
==== find
if ((${#lines[@]} == 0)); then
---- replace
if false; then
==== find
    check_attribution
    if
---- replace
    :
    if
==== find
if [[ ! ${lines[0]} =~ ${GIT_GENERATED} ]]; then
---- replace
if true; then
==== find
      check_subject "${lines[0]}"
---- replace
      :
==== find
      check_body
---- replace
      :
==== find
if ((${#problems[@]} == 0)); then
    exit 0
---- replace
if ((${#problems[@]} == 0)); then
    exit 1
==== find
    printf '  %s\n' "${problems[@]}"
---- replace
    printf ' %s\n' "${problems[@]}"
==== find
  } >&2
  exit 1
---- replace
  } >&2
  exit 0
==== end
MUTANTS

mode=''
find_lines=()
replace_lines=()
flush() {
  local IFS=$'\n'
  if [[ -n ${mode} ]]; then
    add "${find_lines[*]}" "${replace_lines[*]}"
  fi
  find_lines=()
  replace_lines=()
}
while IFS= read -r line; do
  case ${line} in
    '==== find')
      flush
      mode='find'
      ;;
    '---- replace') mode='replace' ;;
    '==== end')
      flush
      mode=''
      ;;
    *)
      if [[ ${mode} == find ]]; then
        find_lines+=("${line}")
      else
        replace_lines+=("${line}")
      fi
      ;;
  esac
done <<<"${spec}"

if ! "${suite}" -q; then
  echo "mutate: the suite fails on the hook as it is; fix that first" >&2
  exit 1
fi

killed=0
survived=()
stale=()
for i in "${!finds[@]}"; do
  find=${finds[i]}
  replace=${replaces[i]}
  rest=${original//"${find}"/}
  count=$(((${#original} - ${#rest}) / ${#find}))
  if ((count != 1)); then
    stale+=("found ${count} times: ${find}")
    continue
  fi
  printf '%s\n' "${original/"${find}"/"${replace}"}" >"${tmp}/commit-msg"
  chmod +x "${tmp}/commit-msg"
  if HOOK=${tmp}/commit-msg "${suite}" -q >/dev/null 2>&1; then
    survived+=("${find}  ->  ${replace}")
  else
    killed=$((killed + 1))
  fi
done

echo "mutate: ${#finds[@]} mutants, ${killed} killed, ${#survived[@]} survived, ${#stale[@]} stale"
for s in "${survived[@]}"; do
  printf 'survived:\n%s\n\n' "${s}"
done
for s in "${stale[@]}"; do
  printf 'stale (must occur exactly once):\n%s\n\n' "${s}"
done
((${#survived[@]} == 0 && ${#stale[@]} == 0))
