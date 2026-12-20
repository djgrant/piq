---
"piqit": patch
---

A scan now rules out directories before piq lists them, with every test. Before, only an exact value such as `{ year: '2024' }` did this. A range, `contains`, `in`, `not`, `exists` or a group was tested on the path of each file, so piq listed every directory first.

With the path `{mailbox}/{date}/{time} {from} - {subject}.md`, this query lists 32 directories instead of 605 in an archive of 1,200 messages, and takes 1.8 ms instead of 9.7 ms:

```ts
const rows = await piq
  .from(mail)
  .scan({
    mailbox: { contains: "inbox", ignoreCase: true },
    date: { gte: "2023-03-01", lte: "2023-03-30" },
  })
  .select("file.path", "frontmatter.subject")
  .exec();
```

The rows do not change. Queries without a scan on a directory's name list the same directories as before. The `piq` command and the Swift library get the same change.
