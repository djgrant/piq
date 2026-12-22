import ctypes
import json
import sys
from collections.abc import Mapping
from pathlib import Path
from typing import Any


class QueryError(ValueError):
    """An engine error, with the source file when available."""

    def __init__(self, message: str, file: str | None = None):
        self.message = message
        self.file = file
        super().__init__(message)


_library = {"darwin": "libpiq.dylib", "win32": "piq.dll"}.get(sys.platform, "libpiq.so")
_engine = ctypes.CDLL(str(Path(__file__).with_name(_library)))
_engine.piq_free.argtypes = [ctypes.c_void_p]
_engine.piq_free.restype = None


def _serialize(value: object) -> dict[Any, Any]:
    if isinstance(value, Mapping):
        return dict(value)
    raise TypeError(f"{type(value).__name__} is not JSON serializable")


encode = json.JSONEncoder(
    ensure_ascii=False, allow_nan=False, default=_serialize, separators=(",", ":")
).encode


def _bind(name: str, buffers: int = 1) -> Any:
    function = getattr(_engine, name)
    function.argtypes = [ctypes.c_char_p, ctypes.c_size_t] * buffers
    # c_char_p would copy the string and lose the pointer we need to free.
    function.restype = ctypes.c_void_p
    return function


_query = _bind("piq_query")
_prepare = _bind("piq_prepare_records")
_run = _bind("piq_run_records", 2)


def _call(function: Any, request: dict[str, Any], *args: Any) -> dict[str, Any]:
    data = encode(request).encode()
    pointer = function(data, len(data), *args)
    try:
        response = ctypes.string_at(pointer)
    finally:
        _engine.piq_free(pointer)
    result: dict[str, Any] = json.loads(response)
    if "error" in result:
        raise QueryError(**result["error"])
    return result


def query(request: dict[str, Any]) -> dict[str, Any]:
    return _call(_query, request)


def prepare_records(request: dict[str, Any]) -> dict[str, Any]:
    return _call(_prepare, request)


def query_records(request: dict[str, Any], records: bytearray) -> dict[str, Any]:
    # Borrow the completed JSON array for the duration of this call.
    buffer = (ctypes.c_char * len(records)).from_buffer(records)
    return _call(_run, request, buffer, len(records))
