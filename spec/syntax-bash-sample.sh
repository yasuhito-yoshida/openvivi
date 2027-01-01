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
