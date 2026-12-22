from __future__ import annotations

from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from typing import Any, Literal, overload

Scalar = str | int | float | bool | None
Bound = str | int | float


@dataclass(frozen=True)
class Constraint:
    _test: dict[str, Any]

    def __invert__(self) -> Constraint:
        return not_(self)


Test = Scalar | Constraint
Fields = Mapping[str, Test]


def _test(value: Test) -> Any:
    return value._test if isinstance(value, Constraint) else value


def equals(value: Scalar, *, ignore_case: bool = False) -> Constraint:
    return Constraint({"equals": value, "ignoreCase": ignore_case})


def in_(values: Iterable[Scalar], *, ignore_case: bool = False) -> Constraint:
    return Constraint({"in": list(values), "ignoreCase": ignore_case})


def contains(text: str, *, ignore_case: bool = False) -> Constraint:
    return Constraint({"contains": text, "ignoreCase": ignore_case})


def word(text: str, *, ignore_case: bool = False) -> Constraint:
    return Constraint({"word": text, "ignoreCase": ignore_case})


def exists(value: bool = True) -> Constraint:
    return Constraint({"exists": value})


def not_(value: Test) -> Constraint:
    return Constraint({"not": _test(value)})


def gt(value: Bound) -> Constraint:
    return Constraint({"gt": value})


def gte(value: Bound) -> Constraint:
    return Constraint({"gte": value})


def lt(value: Bound) -> Constraint:
    return Constraint({"lt": value})


def lte(value: Bound) -> Constraint:
    return Constraint({"lte": value})


@overload
def between(
    lower: str, upper: str, *, left_closed: bool = True, right_closed: bool = True
) -> Constraint: ...
@overload
def between(
    lower: float, upper: float, *, left_closed: bool = True, right_closed: bool = True
) -> Constraint: ...


def between(
    lower: Bound, upper: Bound, *, left_closed: bool = True, right_closed: bool = True
) -> Constraint:
    """Both bounds apply to the same list item."""
    return Constraint(
        {"gte" if left_closed else "gt": lower, "lte" if right_closed else "lt": upper}
    )


@dataclass(frozen=True, init=False)
class Q:
    _condition: dict[str, Any]

    def __init__(self, /, *conditions: Q | Fields, **fields: Test):
        parts = [
            c._condition if isinstance(c, Q) else {k: _test(v) for k, v in c.items()}
            for c in conditions
        ]
        if fields or not parts:
            parts.append({k: _test(v) for k, v in fields.items()})
        object.__setattr__(
            self, "_condition", parts[0] if len(parts) == 1 else {"all": parts}
        )

    def __and__(self, other: Q) -> Q:
        return Q(self, other)

    def __or__(self, other: Q) -> Q:
        result = Q()
        object.__setattr__(
            result, "_condition", {"any": [self._condition, other._condition]}
        )
        return result

    def __bool__(self) -> bool:
        raise TypeError("Combine conditions with & or |")


@dataclass(frozen=True)
class Aggregate:
    _op: Literal["count", "min", "max", "sum", "avg"]
    _path: str | None = None

    def _wire(self, alias: str | None = None) -> str | dict[str, str]:
        if self._op == "count":
            return "count" if alias is None else {"countAs": alias}
        assert self._path is not None
        return {self._op: aliased(alias, self._path)}


def aliased(alias: str | None, path: str) -> str:
    if alias is None:
        return path
    if not alias or "." in alias or "=" in alias:
        raise ValueError(f"Invalid alias {alias!r}")
    return f"{alias}={path}"


def count() -> Aggregate:
    return Aggregate("count")


def min(path: str) -> Aggregate:
    return Aggregate("min", path)


def max(path: str) -> Aggregate:
    return Aggregate("max", path)


def sum(path: str) -> Aggregate:
    return Aggregate("sum", path)


def avg(path: str) -> Aggregate:
    return Aggregate("avg", path)
