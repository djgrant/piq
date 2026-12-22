from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from ._query import Collection, Resolver


@dataclass(frozen=True)
class _Input:
    kind: str
    value: str


def env(name: str) -> _Input:
    """Declares an environment variable that affects the CLI manifest."""
    return _Input("env", name)


def file(path: str | Path) -> _Input:
    """Declares a file or directory that affects the CLI manifest."""
    return _Input("file", str(path))


@dataclass(frozen=True)
class _Config:
    collections: dict[str, Collection | Resolver]
    inputs: Sequence[_Input]


def define_config(
    *, inputs: Sequence[_Input] = (), **collections: Collection | Resolver
) -> _Config:
    """Names collections for the CLI and declares additional cache inputs."""
    for name, source in collections.items():
        if not isinstance(source, (Collection, Resolver)) or source._data:
            raise TypeError(f"Register {name!r} as a Collection or Resolver before building a query")
    return _Config(collections, inputs)
