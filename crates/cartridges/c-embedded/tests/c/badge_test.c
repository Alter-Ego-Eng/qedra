/*
 * Behaviour of the generated badge (model/fixtures/badge.tuml). Hand-written:
 * it checks the generated code against the model, with the same scenarios as
 * the no_std Rust test. Built with the strictest warnings by
 * scripts/check-embedded.sh.
 */
#include <stdio.h>

#include "badge.h"

static int failures = 0;

static void check(bool ok, int line, const char *what)
{
    if (!ok) {
        (void)printf("FAIL line %d: %s\n", line, what);
        failures++;
    }
}

#define CHECK(cond) check((cond), __LINE__, #cond)

int main(void)
{
    wearer_t w;
    CHECK(wearer_init(&w) == BADGE_OK);
    CHECK(wearer_measure(&w, 72) == BADGE_OK);
    CHECK((w.heart_rate == 72U) && (w.readings == 1U));
    CHECK(wearer_measure(&w, 251) != BADGE_OK);
    CHECK(wearer_measure(&w, 181) == BADGE_OK);
    CHECK(w.watch == WEARER_WATCH_ALARMED);
    CHECK(wearer_measure(&w, 72) != BADGE_OK);
    CHECK(wearer_settle(&w) == BADGE_OK);
    if (failures == 0) {
        (void)printf("the badge behaves as its model\n");
    }
    return (failures == 0) ? 0 : 1;
}
