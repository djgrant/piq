---
"piqit": patch
---

Piq now reads YAML mappings that use `? key` followed by `: value`, including mappings inside lists. It also reads empty keys in inline maps and leaves spaces before the colon out of unquoted keys such as `[123 : value]`.
