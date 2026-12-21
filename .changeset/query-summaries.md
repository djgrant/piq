---
"piqit": major
---

Add `groupBy`, `count`, `min`, `max`, `sum`, `avg` and `having`. Use `piq emails --group-by params.sender --count --sort count:desc` to see who sent the most messages. Grouping without aggregates returns distinct keys.

Replace `uniqueBy` with `limitBy`. Migrate `--unique-by params.sender` to `--limit-by params.sender:1`, `.uniqueBy('params.sender')` to `.limitBy('params.sender', 1)` and Swift `.unique(by: "params.sender")` to `.limitBy("params.sender", 1)`. For several fields use a single comma-separated list in the CLI or an array in the SDKs. Increase the limit to keep more documents per group.

Update generators to accept `limitBy` and the new summary keys. Return flat summary rows. Document queries still return namespaced records. Use `name=path` in the CLI to resolve duplicate output names.
