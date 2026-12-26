---
"piqit": patch
---

- Scans on paths with optional segments now keep matching files when a regex spans directories or another segment spells out a leading dot.
- A frontmatter key such as `---draft` no longer ends the block. Spaces and tabs after the closing `---` stay out of the body.
- Piq rounds large binary, octal and hexadecimal integers once, after reading every digit. This fixes incorrect frontmatter values and numeric range matches on paths.
