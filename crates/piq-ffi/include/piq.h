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
 * path, such as "slug". By default piq rejects possible name conflicts before
 * reading files, including a wildcard beside a path from another namespace.
 *
 * For file queries with "keys": "name", add "dynamicNames": true next to
 * "keys" to check wildcard conflicts against the fields in the result. For
 * example, you can select "params.slug" and "frontmatter.*" together unless
 * the wildcard includes "slug". Explicit names must still be distinct.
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
 * Add "searches": true when the resolver applies the "search" of a query itself.
 * Piq then leaves the search out. Otherwise piq searches the records, and it is an
 * error to use a "search" when "fields" does not have "body.raw".
 *
 * The response is NUL-terminated UTF-8 JSON:
 *
 *   {
 *     "fields": ["params.id", "frontmatter.from"],
 *     "limit": 150
 *   }
 *
 * "fields" lists the fields that each record needs, without wildcards. This includes
 * every field that piq searches. "limit" is the limit to give to the resolver. It is
 * null when there is no limit to give, such as when piq searches the records or the
 * query has "limitBy" or requests a summary.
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
 * When piq searches the records, each record that the scan and the filter match
 * needs text in "body.raw".
 *
 * The response has the same form as that of piq_query.
 */
char *piq_query_records(const uint8_t *request, size_t length);

/*
 * Runs a prepared resolver query when its JSON array is in a separate buffer.
 * Pass the same request as piq_prepare_records. The engine can read the array
 * once without scanning it to find the end of the enclosing request.
 */
char *piq_run_records(const uint8_t *request, size_t length,
                      const uint8_t *records, size_t records_length);

void piq_free(char *response);

#endif
