/* The format's core, for C, Swift and Kotlin. Strings in are NUL-terminated
 * UTF-8; strings out are freed with hui_string_free. A NULL result means
 * failure: hui_last_error says why. */
#ifndef HOUNDUI_H
#define HOUNDUI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct HuiParser HuiParser;

/* packs: "device,data" (core is always included); custom: a JSON array of
 * the app's own packs, or NULL. */
HuiParser *hui_parser_new(const char *packs, const char *custom);
/* Feeds len bytes of the model's text. */
void hui_parser_push(HuiParser *p, const uint8_t *chunk, size_t len);
/* The stream is over (truncated: it hit the token limit). */
void hui_parser_finish(HuiParser *p, bool truncated);
/* The ops since the last call, one JSON object per line. */
char *hui_parser_take_ops(HuiParser *p);
/* The finished tree as HTML; one finished node (by id) as it appears in it. */
/* Pictures in the HTML load only from the media origin and these hosts
   (comma-separated), as in the SDKs; with none set, only data: images do. */
void hui_parser_allow_images(HuiParser *p, const char *origin, const char *hosts);
char *hui_parser_html(HuiParser *p);
char *hui_parser_node_html(HuiParser *p, const char *id);
/* The finished tree as JSON, and the validator's verdict as JSON. */
char *hui_parser_tree(HuiParser *p);
char *hui_parser_verdict(HuiParser *p, bool truncated, size_t reqs, bool strict);
void hui_parser_free(HuiParser *p);

/* The system prompt for this catalog. */
char *hui_prompt(const char *packs, const char *custom);

/* Inline text (a table cell, a list item) parsed into spans, as JSON. */
char *hui_inline(const char *text);

char *hui_last_error(void);
void hui_string_free(char *s);

#endif
