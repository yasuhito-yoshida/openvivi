#include <stdio.h>

/*
 * OpenViVi C syntax color check sample.
 * Keywords in this block comment should stay comment-colored.
 */
#define SAMPLE_LIMIT 4
#define TEXT_WITH_KEYWORDS "int return if // still a string"

/* Quoted literals below should use the string color. */
static const char *double_quoted = "if return // not a comment";
static const char single_quoted = '\'';

typedef struct SampleItem {
    unsigned int value;
    const char *label;
} SampleItem;

static int sum_values(const SampleItem *items, int count)
{
    int total = 0;
    for (int index = 0; index < count; ++index) {
        if (items[index].value > 0) {
            total += (int)items[index].value;
        } else {
            continue;
        }
    }
    return total;
}

int main(void)
{
    const SampleItem items[SAMPLE_LIMIT] = {
        {1u, "first"},
        {2u, "second"},
        {3u, "third"},
        {4u, "fourth"},
    };
    const char *comment_markers = "/* not a block */ // not a line comment";
    int integer = 0; /* `int` is inside a longer identifier above. */

    integer = sum_values(items, SAMPLE_LIMIT);
    printf("%s: %d (%s)\n", items[0].label, integer, TEXT_WITH_KEYWORDS);
    printf("comment markers: %s\n", comment_markers);
    printf("quoted literals: %s %c\n", double_quoted, single_quoted);
    return 0;
}

// Line comment: int return if should all use the comment color.

// C23 keyword checks
bool enabled = true;
constexpr int capacity = 8;
nullptr_t empty_value = nullptr;
unsigned _BitInt(17) bits = 0b101u;
int decimal_value = 12wb;
static_assert(capacity > 0);
