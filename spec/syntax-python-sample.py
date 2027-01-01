"""OpenViVi Python syntax color sample.

This module docstring is a string, not a # comment.
"""

import asyncio
from pathlib import Path


async def summarize(items: list[str]) -> dict[str, int]:
    """Count non-empty items without changing the input."""
    result: dict[str, int] = {}
    for item in items:
        if item:
            result[item] = result.get(item, 0) + 1
        else:
            # `return`, `class`, and `if` in this comment keep comment color.
            continue
    return result


async def main() -> None:
    single_quoted = 'single quotes: if, return, and # are string text'
    double_quoted = "double quotes: class, for, and # are string text"
    triple_quoted = """A regular triple-quoted string is also string-colored.
It can span more than one line and is not necessarily a docstring."""
    match = "match is a soft keyword in modern Python"
    case = "case is also a soft keyword"
    type = "type is an ordinary identifier in this highlighter"
    _ = "underscore is not colored as a soft keyword"
    print(single_quoted, double_quoted, triple_quoted)
    print(match, case, type, _)
    print(await summarize(["openvivi", "python", "openvivi"]))


if __name__ == "__main__":
    asyncio.run(main())
