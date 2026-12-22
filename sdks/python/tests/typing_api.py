from dataclasses import dataclass
from typing import Any, assert_type

from piqit import Collection, Record, Request, Resolver, Row, between


@dataclass
class Post:
    slug: str


def slug(row: Row) -> str:
    return str(row["slug"])


async def users(request: Request) -> list[Record]:
    return [{"params": {"id": "1"}}]


async def check() -> None:
    posts = (
        Collection(".", "{slug}.md").filter(score=between(1, 5)).select("params.slug")
    )
    assert_type(posts.all(), list[dict[str, Any]])
    assert_type(posts.first(), Row | None)
    assert_type(posts.one(), Row)
    assert_type(posts.all(Post), list[Post])
    assert_type(posts.first(Post), Post | None)
    assert_type(posts.one(Post), Post)
    assert_type(posts.all(decode=slug), list[str])
    assert_type(posts.first(decode=slug), str | None)
    assert_type(posts.one(decode=slug), str)
    assert_type(await posts.aio.all(), list[dict[str, Any]])
    assert_type(await posts.aio.first(), Row | None)
    assert_type(await posts.aio.one(), Row)
    assert_type(await posts.aio.all(Post), list[Post])
    assert_type(await posts.aio.first(Post), Post | None)
    assert_type(await posts.aio.one(Post), Post)
    assert_type(await posts.aio.all(decode=slug), list[str])
    assert_type(await posts.aio.first(decode=slug), str | None)
    assert_type(await posts.aio.one(decode=slug), str)
    resolver = Resolver(fields=["params.id"], resolve=users)
    assert_type(await resolver.select(slug="params.id").aio.one(Post), Post)
