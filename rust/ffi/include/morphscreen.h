/* The format's core, for C, Swift and Kotlin. Strings in are NUL-terminated
 * UTF-8; strings out are freed with ms_string_free. A NULL result means
 * failure: ms_last_error says why. */
#ifndef MORPHSCREEN_H
#define MORPHSCREEN_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct MsParser MsParser;

/* packs: "device,data" (core is always included); custom: a JSON array of
 * the app's own packs, or NULL. */
MsParser *ms_parser_new(const char *packs, const char *custom);
/* Feeds len bytes of the model's text. */
void ms_parser_push(MsParser *p, const uint8_t *chunk, size_t len);
/* The stream is over (truncated: it hit the token limit). */
void ms_parser_finish(MsParser *p, bool truncated);
/* The ops since the last call, one JSON object per line. */
char *ms_parser_take_ops(MsParser *p);
/* The finished tree as HTML; one finished node (by id) as it appears in it. */
/* Pictures in the HTML load only from the media origin and these hosts
   (comma-separated), as in the SDKs; with none set, only data: images do. */
void ms_parser_allow_images(MsParser *p, const char *origin, const char *hosts);
char *ms_parser_html(MsParser *p);
char *ms_parser_node_html(MsParser *p, const char *id);
/* The finished tree as JSON, and the validator's verdict as JSON. */
char *ms_parser_tree(MsParser *p);
char *ms_parser_verdict(MsParser *p, bool truncated, size_t reqs, bool strict);
void ms_parser_free(MsParser *p);

/* The system prompt for this catalog. */
char *ms_prompt(const char *packs, const char *custom);

/* Inline text (a table cell, a list item) parsed into spans, as JSON. */
char *ms_inline(const char *text);

char *ms_last_error(void);
void ms_string_free(char *s);

#endif
