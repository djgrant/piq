#ifndef PIQ_H
#define PIQ_H

#include <stddef.h>
#include <stdint.h>

/*
 * Each function except piq_free takes a request of `length` bytes, and returns a
 * response that the caller must pass to piq_free. All of the functions are safe to
 * call from several threads at once.
 *
 * When a request fails, the response is { "error": { "message": "..." } }. The
 * error also has a "file" when a document caused it.
 */

/*
 * Runs a query on files. The request is UTF-8 JSON:
 *
 *   {
 *     "root": "/work/blog",
 *     "collection": { "base": "posts", "path": "{year}/{slug}.md" },
 *     "query": { "select": ["params.slug", "frontmatter.title"], "limit": 10 }
 *   }
 *
 * Add "keys": "name" to name the values in a row by the last part of their
 * path, such as "slug". It is an error to select paths that can have the same
 * name, which includes a wildcard beside a path from another namespace.
 *
 * Add a "search" to the query to find text, such as "search": "door code".
 *
 * The response is NUL-terminated UTF-8 JSON, with rows keyed by select path:
 *
 *   { "rows": [{ "params.slug": "hello", "frontmatter.title": "Hello" }] }
 */
char *piq_query(const uint8_t *request, size_t length);

/*
 * Checks a query for a custom resolver, and returns what to ask the resolver for.
 * Call this before the resolver fetches any records. The request is UTF-8 JSON:
 *
 *   {
 *     "fields": ["params.id", "frontmatter.from", "frontmatter.date"],
 *     "query": {
 *       "filter": { "from": { "contains": "acme" } },
 *       "select": ["params.id"],
 *       "offset": 100,
 *       "limit": 50
 *     }
 *   }
 *
 * "fields" lists every field that the resolver has. "query" and "keys" are the
 * same as for piq_query. It is an error to use any other field in the query.
 *
 * The response is NUL-terminated UTF-8 JSON:
 *
 *   {
 *     "fields": ["params.id", "frontmatter.from"],
 *     "fieldsWithoutSearch": ["params.id", "frontmatter.from"],
 *     "limit": 150
 *   }
 *
 * "fields" lists the fields that each record needs, without wildcards. "limit" is
 * the limit to give to the resolver, or null when there is no limit to give.
 *
 * When the query has a "search", "fields" also has every field that piq searches.
 * "fieldsWithoutSearch" does not have them, as they are not needed when the resolver
 * searches the text itself. Without a "search", both lists are the same.
 */
char *piq_prepare_records(const uint8_t *request, size_t length);

/*
 * Runs a query on the records that a custom resolver returned. The request is the
 * same as for piq_prepare_records, with the records added:
 *
 *   "records": [
 *     { "params": { "id": "a" }, "frontmatter": { "from": "sales@acme.com" } }
 *   ]
 *
 * Add "searched": true when the resolver has already searched the text. Piq then
 * does not apply the "search" of the query. Otherwise, a query with a "search"
 * fails if "fields" does not have "body.raw", or if a record that the scan and the
 * filter match has no text in it.
 *
 * The response has the same form as that of piq_query.
 */
char *piq_query_records(const uint8_t *request, size_t length);

void piq_free(char *response);

#endif
