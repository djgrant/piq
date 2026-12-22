import ctypes
import json
import sys
from pathlib import Path
from typing import Any, Callable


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


def _bind(name: str) -> Callable[[dict[str, Any]], dict[str, Any]]:
    function = getattr(_engine, name)
    function.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
    # c_char_p would copy the string and lose the pointer we need to free.
    function.restype = ctypes.c_void_p

    def call(request: dict[str, Any]) -> dict[str, Any]:
        data = json.dumps(request, ensure_ascii=False, allow_nan=False).encode()
        pointer = function(data, len(data))
        try:
            response = ctypes.string_at(pointer)
        finally:
            _engine.piq_free(pointer)
        result: dict[str, Any] = json.loads(response)
        if "error" in result:
            raise QueryError(**result["error"])
        return result

    return call


query = _bind("piq_query")
prepare_records = _bind("piq_prepare_records")
query_records = _bind("piq_query_records")
