from __future__ import annotations

import asyncio
import inspect
from abc import ABC, abstractmethod
from collections.abc import (
    AsyncIterable,
    Awaitable,
    Callable,
    Iterable,
    Mapping,
    Sequence,
)
from copy import deepcopy
from dataclasses import dataclass, field, replace
from itertools import islice
from pathlib import Path
from typing import Any, Literal, Self, TypeVar, overload

from . import _engine
from ._conditions import Aggregate, Fields, Q, Test, aliased
from ._engine import QueryError

T = TypeVar("T")
Row = dict[str, Any]
Keys = Literal["name", "path"]
Record = Mapping[str, Mapping[str, Any] | None]
Records = Iterable[Record] | AsyncIterable[Record]


class NoRowsError(LookupError):
    """one() found no matching row."""


class MultipleRowsError(LookupError):
    """one() found more than one matching row."""


@dataclass(frozen=True)
class Request:
    """The fields and query conditions for a resolver.

    Only stop at limit if you have applied all filters, sorting and any
    search you handle. The limit includes the offset. None means the
    resolver must return all potential matches.
    """

    fields: tuple[str, ...]
    scan: Mapping[str, Any]
    filter: Mapping[str, Any]
    search: str | None
    sort: tuple[Mapping[str, str], ...]
    limit: int | None


def _decoder(
    model: type[T] | None, decode: Callable[[Row], T] | None
) -> Callable[[Row], T] | None:
    if model is None:
        return decode
    if decode is not None:
        raise TypeError("Choose either a model or decode")
    return lambda row: model(**row)


def _decode(rows: list[Row], decode: Callable[[Row], T] | None) -> list[Any]:
    return rows if decode is None else [decode(row) for row in rows]


def _single(
    rows: list[Row],
    decode: Callable[[Row], T] | None,
    required: bool,
) -> Any:
    if not rows:
        if required:
            raise NoRowsError("Expected exactly one row, got no rows")
        return None
    if len(rows) > 1:
        raise MultipleRowsError("Expected exactly one row, got multiple rows")
    return rows[0] if decode is None else decode(rows[0])


@dataclass(frozen=True, kw_only=True)
class Query(ABC):
    _data: dict[str, Any] = field(default_factory=dict)
    _keys: Keys = "name"

    def query(self, query: Mapping[str, Any], *, keys: Keys = "name") -> Self:
        """Start a new query in the shared JSON format."""
        return replace(self, _data=deepcopy(dict(query)), _keys=keys)

    def keys(self, keys: Keys) -> Self:
        return replace(self, _keys=keys)

    def _with(self, key: str, value: Any) -> Self:
        return replace(self, _data={**self._data, key: value})

    def _append(self, key: str, values: Iterable[Any]) -> Self:
        return self._with(key, [*self._data.get(key, []), *values])

    def _where(self, key: str, condition: Q) -> Self:
        value = condition._condition
        if key in self._data:
            previous = self._data[key]
            grouped = any(
                isinstance(c.get(name), list)
                for c in (previous, value)
                for name in ("all", "any")
            )
            if not grouped and previous.keys().isdisjoint(value):
                value = {**previous, **value}
            elif (
                isinstance(previous.get("all"), list)
                and previous["all"]
                and len(previous) == 1
            ):
                value = {"all": [*previous["all"], value]}
            else:
                value = {"all": [previous, value]}
        return self._with(key, value)

    def scan(self, /, *conditions: Q | Fields, **fields: Test) -> Self:
        return self._where("scan", Q(*conditions, **fields))

    def filter(self, /, *conditions: Q | Fields, **fields: Test) -> Self:
        return self._where("filter", Q(*conditions, **fields))

    def having(self, /, *conditions: Q | Fields, **fields: Test) -> Self:
        return self._where("having", Q(*conditions, **fields))

    def search(self, text: str) -> Self:
        # Check each search before joining them. Otherwise a second search
        # can hide an empty term or close an unmatched quote.
        spaces = "\t\n\v\f\r \xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000\ufeff"
        parts = [self._data["search"], text] if "search" in self._data else [text]
        for part in parts:
            if (
                not isinstance(part, str)
                or not part.strip(spaces)
                or part.count('"') % 2
            ):
                raise QueryError("A search needs text with balanced double quotes")
        return self._with("search", " ".join(parts))

    def sort(self, *paths: str) -> Self:
        return self._append(
            "sort",
            (
                {
                    "path": path.removeprefix("-"),
                    "direction": "desc" if path.startswith("-") else "asc",
                }
                for path in paths
            ),
        )

    def limit_by(self, fields: str | Sequence[str], n: int) -> Self:
        if "limitBy" in self._data:
            raise QueryError("Pass all fields to a single limit_by call")
        return self._with(
            "limitBy",
            {
                "fields": [fields] if isinstance(fields, str) else list(fields),
                "limit": n,
            },
        )

    def offset(self, n: int) -> Self:
        return self._with("offset", n)

    def limit(self, n: int) -> Self:
        return self._with("limit", n)

    def select(self, /, *paths: str, **aliases: str) -> Self:
        return self._append(
            "select", [*paths, *(aliased(k, v) for k, v in aliases.items())]
        )

    def group_by(self, /, *paths: str, **aliases: str) -> Self:
        return self._append(
            "groupBy", [*paths, *(aliased(k, v) for k, v in aliases.items())]
        )

    def aggregate(self, /, *ops: Aggregate, **aliases: Aggregate) -> Self:
        return self._append(
            "aggregates",
            [*(op._wire() for op in ops), *(op._wire(k) for k, op in aliases.items())],
        )

    def __bool__(self) -> bool:
        raise TypeError("Call all(), first() or one() to execute a query")

    def _cap(self, n: int) -> Self:
        limit = self._data.get("limit")
        return (
            self.limit(n)
            if limit is None or (type(limit) is int and limit > n)
            else self
        )

    @abstractmethod
    def _rows(self) -> list[Row]: ...

    async def _arows(self) -> list[Row]:
        return await asyncio.to_thread(self._rows)

    @property
    def aio(self) -> AsyncQuery:
        return AsyncQuery(self)

    @overload
    def all(self) -> list[Row]: ...
    @overload
    def all(self, model: type[T]) -> list[T]: ...
    @overload
    def all(self, *, decode: Callable[[Row], T]) -> list[T]: ...

    def all(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = self._rows()
        return _decode(rows, convert)

    @overload
    def first(self) -> Row | None: ...
    @overload
    def first(self, model: type[T]) -> T | None: ...
    @overload
    def first(self, *, decode: Callable[[Row], T]) -> T | None: ...

    def first(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = self._cap(1)._rows()
        return _single(rows, convert, False)

    @overload
    def one(self) -> Row: ...
    @overload
    def one(self, model: type[T]) -> T: ...
    @overload
    def one(self, *, decode: Callable[[Row], T]) -> T: ...

    def one(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = self._cap(2)._rows()
        return _single(rows, convert, True)


@dataclass(frozen=True)
class AsyncQuery:
    _query: Query

    @overload
    async def all(self) -> list[Row]: ...
    @overload
    async def all(self, model: type[T]) -> list[T]: ...
    @overload
    async def all(self, *, decode: Callable[[Row], T]) -> list[T]: ...

    async def all(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = await self._query._arows()
        return (
            rows if convert is None else await asyncio.to_thread(_decode, rows, convert)
        )

    @overload
    async def first(self) -> Row | None: ...
    @overload
    async def first(self, model: type[T]) -> T | None: ...
    @overload
    async def first(self, *, decode: Callable[[Row], T]) -> T | None: ...

    async def first(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = await self._query._cap(1)._arows()
        if convert is None:
            return _single(rows, None, False)
        return await asyncio.to_thread(_single, rows, convert, False)

    @overload
    async def one(self) -> Row: ...
    @overload
    async def one(self, model: type[T]) -> T: ...
    @overload
    async def one(self, *, decode: Callable[[Row], T]) -> T: ...

    async def one(
        self, model: type[T] | None = None, *, decode: Callable[[Row], T] | None = None
    ) -> Any:
        convert = _decoder(model, decode)
        rows = await self._query._cap(2)._arows()
        if convert is None:
            return _single(rows, None, True)
        return await asyncio.to_thread(_single, rows, convert, True)


@dataclass(frozen=True)
class Collection(Query):
    base: str | Path
    path: str
    fields: Sequence[str | dict[str, Any]] | None = None
    body: Sequence[str] | None = None

    def __post_init__(self) -> None:
        if self.body is not None:
            object.__setattr__(self, "body", tuple(self.body))

    def _rows(self) -> list[Row]:
        response = _engine.query(
            {
                "root": str(Path.cwd()),
                "dynamicNames": True,
                "collection": {
                    "base": str(self.base),
                    "path": self.path,
                    "body": self.body or (),
                },
                "keys": self._keys,
                "query": self._data,
            }
        )
        rows: list[Row] = response["rows"]
        return rows


@dataclass(frozen=True)
class Resolver(Query):
    """Fetch candidate records after piq validates the query.

    With name keys, piq rejects possible wildcard conflicts before calling
    resolve. Use keys("path") to keep the full names instead.
    """

    fields: Sequence[str]
    resolve: Callable[[Request], Records | Awaitable[Records]]
    searches: bool = False

    def __post_init__(self) -> None:
        object.__setattr__(self, "fields", tuple(self.fields))

    def _payload(self) -> dict[str, Any]:
        return {
            "fields": self.fields,
            "searches": self.searches,
            "keys": self._keys,
            "query": self._data,
        }

    def _start(
        self,
    ) -> tuple[list[Row] | AsyncIterable[Record] | Awaitable[Records], _Batch]:
        prepared = _engine.prepare_records(self._payload())
        data = deepcopy(self._data)
        summary = data.get("groupBy") or data.get("aggregates")
        request = Request(
            fields=tuple(prepared["fields"]),
            scan=data.get("scan", {}),
            filter=data.get("filter", {}),
            search=data.get("search"),
            sort=() if summary else tuple(data.get("sort", [])),
            limit=prepared["limit"],
        )
        # A later record can still match or sort ahead of the current rows.
        limit = request.limit
        if limit and (request.scan or request.filter or request.sort):
            limit = None
        batch = _Batch(self._payload(), request.fields, limit)
        records = self.resolve(request)
        if isinstance(records, (AsyncIterable, Awaitable)):
            return records, batch
        # A cursor can be tied to the thread that called the resolver.
        return batch.collect(records), batch

    def _rows(self) -> list[Row]:
        records, _ = self._start()
        if isinstance(records, (AsyncIterable, Awaitable)):
            if inspect.iscoroutine(records):
                records.close()
            raise TypeError(
                "Use await query.aio.all(), first() or one() with an async resolver"
            )
        return records

    async def _arows(self) -> list[Row]:
        records, batch = await asyncio.to_thread(self._start)
        if isinstance(records, Awaitable):
            resolved = await records
            if not isinstance(resolved, AsyncIterable):
                return await asyncio.to_thread(batch.collect, resolved)
            records = resolved
        if not isinstance(records, AsyncIterable):
            return records
        iterator = aiter(records)
        try:
            if batch.limit != 0:
                async for record in iterator:
                    batch.append(record)
                    if batch.size == batch.limit:
                        break
                    if batch.size % _CHUNK_SIZE == 0:
                        await asyncio.sleep(0)
        finally:
            if close := getattr(iterator, "aclose", None):
                await close()
        return await asyncio.to_thread(batch.finish)


_CHUNK_SIZE = 256


class _Batch:
    def __init__(
        self, request: dict[str, Any], fields: tuple[str, ...], limit: int | None
    ):
        self.request = request
        self.limit = limit
        self.data = bytearray(b"[")
        self.size = 0
        self.keep: dict[str, set[str]] = {}
        unused = set(request["fields"]).difference(fields)
        self.project = bool(unused)
        for path in fields:
            namespace, name = path.split(".", 1)
            self.keep.setdefault(namespace, set()).add(name)
        self.complete = self.keep.keys() - {path.split(".", 1)[0] for path in unused}

    def _project(self, record: Record) -> Record:
        if type(record) is dict:
            if record.keys() <= self.complete:
                return record
        elif not isinstance(record, Mapping):
            return record
        # Resolvers can already restrict their output to the requested
        # fields. Copy only when there is data to remove.
        result: dict[str, Any] | None = None
        for namespace, values in record.items():
            if type(values) is not dict and not isinstance(values, Mapping):
                # Rust still checks the shape of unselected namespaces.
                continue
            names = self.keep.get(namespace)
            if names and values.keys() <= names:
                continue
            if result is None:
                result = dict(record)
            if names:
                result[namespace] = {k: values[k] for k in names if k in values}
            else:
                del result[namespace]
        return record if result is None else result

    def append(self, record: Record) -> None:
        # Encode before advancing the iterator. Its next yield may mutate
        # any nested value, even inside a read-only mapping view.
        if self.size:
            self.data.extend(b",")
        self.data.extend(
            _engine.encode(self._project(record) if self.project else record).encode()
        )
        self.size += 1

    def collect(self, records: Iterable[Record]) -> list[Row]:
        if isinstance(records, (list, tuple)):
            end = len(records) if self.limit is None else min(self.limit, len(records))
            # Bound the time the JSON encoder can hold the GIL in one call.
            for start in range(0, end, _CHUNK_SIZE):
                chunk = records[start : min(start + _CHUNK_SIZE, end)]
                if start:
                    self.data.extend(b",")
                values = [self._project(r) for r in chunk] if self.project else chunk
                self.data.extend(_engine.encode(values)[1:-1].encode())
        else:
            iterator = iter(records)
            try:
                for record in islice(iterator, self.limit):
                    self.append(record)
            finally:
                if close := getattr(iterator, "close", None):
                    close()
        return self.finish()

    def finish(self) -> list[Row]:
        self.data.extend(b"]")
        rows: list[Row] = _engine.query_records(self.request, self.data)["rows"]
        return rows
