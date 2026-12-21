---
"piqit": patch
---

A scan can now rule out directories before piq lists them, with every test. Before, only an exact value such as `{ year: '2024' }` did this. A range, `contains`, `in`, `not`, `exists` or a group was tested on the path of each file, so piq listed every directory first.

With the path `{mailbox}/{date}/{time} {from} - {subject}.md`, this query lists 33 directories instead of 605 in an archive of 1,200 messages, and takes 1.5 ms instead of 8.2 ms:

```ts
const rows = await piq
  .from(mail)
  .scan({
    mailbox: { contains: "inbox", ignoreCase: true },
    date: { gte: "2023-03-01", lt: "2023-04-01" },
  })
  .select("file.path", "frontmatter.subject")
  .exec();
```

This applies to the directories before the first optional segment of the path, such as `{year}` in `{year}/<{month}/>{slug}.md`. The others are listed as before.

The rows do not change. A query no longer fails when the scan rules out a directory that cannot be read. Queries without a scan on a directory's name list the same directories as before. The `piq` command and the Swift library get the same change.
