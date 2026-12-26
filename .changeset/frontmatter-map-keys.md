---
"piqit": patch
---

Piq now reads YAML mappings that use `? key` followed by `: value`, including mappings inside lists. It also reads empty keys in inline maps and leaves spaces before the colon out of unquoted keys such as `[123 : value]`.

Path patterns with optional directories now find files when a regex uses some or all of the omitted directories. For example, `<archive/>posts/{section:.+}/{slug}.md` finds `posts/a/b/story.md` with `section` set to `a/b`.
