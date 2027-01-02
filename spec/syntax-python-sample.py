"""OpenViVi Python syntax color sample.

This module docstring is a string, not a # comment.
"""

import asyncio
from pathlib import Path


def operator_examples(left: int, right: int) -> int:
    """Exercise symbolic operators; word operators stay keyword-colored."""
    quotient = left / right
    value = left + right - 1 * 2 // 1 % 7 ** 2
    value = (value << 1) >> 1
    value = (value & left) | (right ^ ~left)
    comparisons = (left == right) + (left != right) + (left < right)
    comparisons += (left > right) + (left <= right) + (left >= right)
    logical = left and right or not left
    selected = value if (limit := comparisons) >= 0 else right
    if False:
        # Parsed but never executed: show all augmented operator forms.
        value += 1; value -= 1; value *= 2; value /= 2; value //= 2
        value %= 7; value **= 2; value <<= 1; value >>= 1
        value &= left; value |= right; value ^= left
        matrix_product = [[1]] @ [[1]]
        matrix_product @= matrix_product
    return int(selected + quotient + int(bool(logical)) + limit)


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
    print("operator checks:", operator_examples(7, 3))
    print(await summarize(["openvivi", "python", "openvivi"]))


if __name__ == "__main__":
    asyncio.run(main())
