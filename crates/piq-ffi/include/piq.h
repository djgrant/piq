#ifndef PIQ_H
#define PIQ_H

#include <stddef.h>
#include <stdint.h>

/*
 * Runs a query. The request is UTF-8 JSON:
 *
 *   {
 *     "root": "/work/blog",
 *     "collection": { "base": "posts", "path": "{year}/{slug}.md" },
 *     "query": { "select": ["params.slug", "frontmatter.title"], "limit": 10 }
 *   }
 *
 * The response is NUL-terminated UTF-8 JSON, with rows keyed by select path:
 *
 *   { "rows": [{ "params.slug": "hello", "frontmatter.title": "Hello" }] }
 *   { "error": { "message": "...", "file": "..." } }
 *
 * The caller must pass the response to piq_free. Safe to call from several
 * threads at once.
 */
char *piq_query(const uint8_t *request, size_t length);

void piq_free(char *response);

#endif
