---
"piqit": patch
---

Filters on numbers with many digits, such as `1700000059.4987845`, compare the exact number. Before, the last digit could change, so `equals` did not match.
