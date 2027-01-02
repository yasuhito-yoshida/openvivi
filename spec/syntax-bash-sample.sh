#!/usr/bin/env bash
# OpenViVi Bash syntax color sample.
# `if`, `then`, and `fi` in comments should keep the comment color.

set -u

single_quoted='single quotes: if, then, and # are string text'
double_quoted="double quotes: class, for, and # are string text"
echo "$single_quoted"
echo "$double_quoted"

if [[ -n "${1:-}" ]]; then
    name=$1
else
    name="OpenViVi"
fi

case "$name" in
    OpenViVi)
        echo "Hello from Bash"
        ;;
    *)
        echo "Hello, $name"
        ;;
esac

for word in Python Bash; do
    printf 'language: %s\n' "$word"
done

while false; do
    echo "This loop demonstrates while and do"
done

# Reserved words after control operators should be recognized.
true && if true; then
    printf '%s\n' "if after &&"
fi

false || if true; then
    printf '%s\n' "if after ||"
fi

true & if true; then
    printf '%s\n' "if after background operator"
fi
wait

# Reserved words in ordinary argument positions should stay plain.
printf '%s\n' if then fi for while case

# Control, pipeline, and redirection operators use the operator color.
if ! false; then
    printf '%s\n' "$name" | cat >/dev/null
    printf '%s\n' "$name" |& cat >/dev/null
    printf '%s\n' "$name" 2>&1 >/dev/null
    printf '%s\n' "$name" &>/dev/null
    printf '%s\n' "$name" &>>/dev/null
    cat </dev/null <<<"$name" >/dev/null
    cat <<'EOF' >/dev/null
here-document operator check
EOF
    : <>/dev/null
    : >|/dev/null
fi

# The alternate case terminators are distinct longest-match tokens.
case "$name" in
    OpenViVi) printf '%s\n' 'matched first clause' ;;&
    Open*) printf '%s\n' 'rechecked next pattern' ;&
    *) printf '%s\n' 'fall-through clause' ;;
esac

# These expansions are deliberately outside the simple lexer scope.
# Their inner control words should stay in the normal text color.
message=$(if true; then printf '%s' 'if then fi'; fi)
counter=0
counter=$((counter + 1))
printf '%s (counter=%s)\n' "$message" "$counter"
