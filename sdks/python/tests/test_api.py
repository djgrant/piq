import asyncio
import sqlite3
import unittest
from collections import UserDict
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from importlib.util import find_spec
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Barrier, get_ident
from types import MappingProxyType

from piqit import (
    Collection,
    MultipleRowsError,
    NoRowsError,
    Q,
    QueryError,
    Request,
    Resolver,
    avg,
    between,
    contains,
    count,
    equals,
    exists,
    gt,
    gte,
    in_,
    lt,
    lte,
    max,
    min,
    not_,
    sum,
    word,
)


@dataclass
class Post:
    slug: str
    title: str


class Files(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name) / "content/posts"
        (self.base / "2026").mkdir(parents=True)
        for n in range(1, 6):
            (self.base / f"2026/{n}.md").write_text(
                f"---\nstatus: published\nauthor: Jo\ntitle: Post {n}\ndate: {n}\nrating: {n}\n"
                "tags: [python]\nsummary: null\n---\nPython query\n",
                encoding="utf8",
            )
        self.posts = Collection(base=self.base, path="{year}/{slug}.md")

    async def test_plan(self):
        posts = Collection(base=Path(self.base), path="{year}/{slug}.md")
        published = posts.scan(year=2026).filter(status="published")
        recent = (
            published.filter(Q(tags="python") | Q(featured=True))
            .sort("-frontmatter.date")
            .select("params.slug", title="frontmatter.title")
            .limit(10)
        )
        rows = recent.all()
        articles = recent.all(Post)
        latest = recent.first(Post)
        self.assertEqual(rows[0], {"slug": "5", "title": "Post 5"})
        self.assertEqual(latest, Post("5", "Post 5"))
        self.assertEqual(await recent.aio.all(Post), articles)
        stats = (
            published.group_by(author="frontmatter.author")
            .aggregate(articles=count(), rating=avg("frontmatter.rating"))
            .having(articles=gte(5))
            .sort("-articles")
            .all()
        )
        self.assertEqual(stats, [{"author": "Jo", "articles": 5, "rating": 3}])
        self.assertEqual(
            published.group_by("frontmatter.author").all(), [{"author": "Jo"}]
        )
        self.assertEqual(
            published.aggregate(
                min("frontmatter.rating"),
                max("frontmatter.rating"),
                sum("frontmatter.rating"),
            ).one(),
            {"min_rating": 1, "max_rating": 5, "sum_rating": 15},
        )

    def test_immutable_path_only(self):
        q = self.posts.select("params.slug")
        repr(q)
        with self.assertRaises(TypeError):
            bool(q)
        with self.assertRaises(TypeError):
            iter(q)
        (self.base / "2026/0.md").write_bytes(b"\xff")
        self.assertEqual(q.first(), {"slug": "0"})
        self.assertEqual(q.offset(1).first(), {"slug": "1"})
        self.assertEqual(len(q.all()), 6)
        (self.base / "2026/0.md").unlink()
        self.assertEqual(q.first(), {"slug": "1"})

    def test_output(self):
        q = self.posts.select("frontmatter.summary", "frontmatter.absent")
        self.assertEqual(q.first(), {"summary": None})
        self.assertEqual(q.keys("path").first(), {"frontmatter.summary": None})
        with self.assertRaises(QueryError):
            self.posts.select("params.slug", "frontmatter.slug").all()
        with self.assertRaises(QueryError):
            self.posts.select("frontmatter.*", title="params.slug").all()
        with self.assertRaises(QueryError):
            self.posts.aggregate(dup=count(), dup2=avg("frontmatter.rating")).aggregate(
                dup=count()
            ).all()

    def test_search_and_limits(self):
        q = (
            self.posts.search("python")
            .search("query")
            .sort("params.year", "-params.slug")
            .limit_by(["params.year", "frontmatter.author"], 2)
        )
        self.assertEqual(q.select("params.slug").all(), [{"slug": "5"}, {"slug": "4"}])
        for bad in ('"', "\ufeff"):
            with self.assertRaises(QueryError):
                self.posts.search(bad).search("valid").all()

    @unittest.skipUnless(find_spec("pydantic"), "Optional Pydantic dependency")
    def test_pydantic(self):
        from pydantic import BaseModel

        class Article(BaseModel):
            slug: str

        self.assertEqual(
            self.posts.select("params.slug").first(Article), Article(slug="1")
        )


class Records(unittest.IsolatedAsyncioTestCase):
    def test_plan(self):
        def fetch_users(request: Request):
            yield {"params": {"id": "42"}, "frontmatter": {"name": "Alice"}}

        users = Resolver(fields=["params.id", "frontmatter.name"], resolve=fetch_users)
        names = users.filter(name="Alice").select("params.id").all()
        self.assertEqual(names, [{"id": "42"}])

    def test_constraints(self):
        rows = [{"frontmatter": {"a.b": [1, 9], "name": "Émile", "all": True}}]
        q = Resolver(
            ["frontmatter.a.b", "frontmatter.name", "frontmatter.all", "frontmatter.x"],
            lambda r: rows,
        ).select("frontmatter.name")
        self.assertEqual(q.filter({"a.b": between(2, 8)}).all(), [])
        self.assertEqual(
            q.filter({"a.b": gt(2)}).filter({"a.b": lt(8)}).one(), {"name": "Émile"}
        )
        self.assertTrue(
            q.filter(Q({"a.b": lte(1)}) & (Q(x=exists(False)) | Q(all=False))).all()
        )
        for test in (
            contains("mil"),
            word("émile", ignore_case=True),
            in_(["émile"], ignore_case=True),
            ~equals("Alice"),
            not_(None),
        ):
            self.assertTrue(q.filter(name=test).all())

    async def test_cardinality(self):
        requests = []

        def resolve(r):
            requests.append(r)
            return [{"params": {"id": str(i)}} for i in range(4)]

        q = Resolver(["params.id"], resolve).select("params.id")
        with self.assertRaises(MultipleRowsError):
            q.one()
        self.assertEqual(requests[-1].limit, 2)
        with self.assertRaises(NoRowsError):
            await q.limit(0).aio.one()
        self.assertEqual(requests[-1].limit, 0)
        self.assertIsNone(q.limit(0).first())
        self.assertEqual(q.offset(1).limit(1).one(decode=lambda r: r["id"]), "1")
        self.assertEqual(requests[-1].limit, 2)
        self.assertEqual(await q.offset(2).aio.first(decode=lambda r: r["id"]), "2")
        self.assertEqual(requests[-1].limit, 3)

    async def test_callback_modes(self):
        main = get_ident()

        def blocking(request):
            self.assertNotEqual(get_ident(), main)
            yield {"params": {"id": "42"}}

        async def coroutine(request):
            return blocking(request)

        async def stream(request):
            yield {"params": {"id": "42"}}

        for fn in (blocking, coroutine, stream):
            q = Resolver(["params.id"], fn).select("params.id")
            self.assertEqual(await q.aio.one(), {"id": "42"})
            if fn is not blocking:
                with self.assertRaisesRegex(TypeError, "aio"):
                    q.all()

    async def test_concurrent_sqlite_resolvers(self):
        workers = 6
        asyncio.get_running_loop().set_default_executor(ThreadPoolExecutor(workers))
        ready = Barrier(workers, timeout=10)
        closed = []

        def resolve(request):
            owner = get_ident()
            db = sqlite3.connect(":memory:")
            cursor = db.execute("SELECT 1 UNION ALL SELECT 2")
            ready.wait()

            def rows():
                try:
                    for (value,) in cursor:
                        yield {"params": {"id": value}}
                finally:
                    cursor.close()
                    db.close()
                    closed.append((owner, get_ident()))

            return rows()

        query = Resolver(["params.id"], resolve).select("params.id")
        results = await asyncio.gather(*(query.aio.all() for _ in range(workers)))
        self.assertEqual(results, [[{"id": 1}, {"id": 2}]] * workers)
        self.assertEqual(len(closed), workers)
        for owner, cleanup in closed:
            self.assertEqual(owner, cleanup)

    async def test_reused_nested_records(self):
        def records(request):
            record = {"params": {}, "frontmatter": {"items": [{"n": None}]}}
            for i in range(3):
                record["params"]["id"] = i
                record["frontmatter"]["items"][0]["n"] = i
                yield record

        async def stream(request):
            for record in records(request):
                yield record

        fields = ["params.id", "frontmatter.items"]
        expected = [{"id": i, "items": [{"n": i}]} for i in range(3)]
        query = Resolver(fields, records).select(*fields)
        self.assertEqual(query.all(), expected)
        self.assertEqual(await query.aio.all(), expected)
        self.assertEqual(
            await Resolver(fields, stream).select(*fields).aio.all(), expected
        )

    async def test_projection_across_batches(self):
        fields = ["params.id", "frontmatter.name", "frontmatter.extra", "body.raw"]
        records = [
            {
                "params": {"id": i},
                "frontmatter": {"name": "Café", "extra": object()},
                "body": {"raw": object()},
            }
            for i in range(600)
        ]

        async def stream(request):
            for row in records:
                yield row

        for resolve in (lambda _: records, lambda _: iter(records), stream):
            q = Resolver(fields, resolve).filter(name="Café").select("params.id")
            self.assertEqual(await q.aio.all(), [{"id": i} for i in range(600)])
        self.assertIn("extra", records[0]["frontmatter"])
        self.assertIn("body", records[0])
        q = Resolver(fields, lambda _: records).select("params.id")
        self.assertEqual(q.offset(512).first(), {"id": 512})
        self.assertEqual(q.limit(0).all(), [])
        self.assertEqual(
            Resolver(fields, lambda _: records).aggregate(count()).one(), {"count": 600}
        )

    def test_invalid_unselected_namespace(self):
        users = Resolver(["params.id", "body.raw"], lambda _: [{"body": 42}])
        with self.assertRaisesRegex(QueryError, "expected a map"):
            users.select("params.id").all()

    async def test_generator_cleanup(self):
        threads = []

        def resolve(request):
            threads.append(get_ident())
            try:
                yield {"params": {"id": "a"}}
            finally:
                threads.append(get_ident())

        users = Resolver(["params.id"], resolve)
        await users.select("params.id").aio.first()
        self.assertNotEqual(threads[0], get_ident())
        self.assertEqual(threads, [threads[0], threads[0]])

    async def test_generator_limits(self):
        def records(request):
            for i in range(3):
                yield UserDict(params=MappingProxyType({"id": str(i)}))
            self.fail("Fetched beyond the offset and limit")

        async def stream(request):
            for row in records(request):
                yield row

        q = Resolver(["params.id"], records).select("params.id")
        self.assertEqual(q.offset(2).first(), {"id": "2"})
        with self.assertRaises(MultipleRowsError):
            q.offset(1).one()
        for fn in (stream, records):
            q = Resolver(["params.id"], fn).select("params.id")
            self.assertEqual(await q.offset(2).aio.first(), {"id": "2"})
            with self.assertRaises(MultipleRowsError):
                await q.offset(1).aio.one()

    async def test_later_records_can_match(self):
        async def stream(request):
            for i in range(3):
                yield {"params": {"id": str(i)}}

        q = Resolver(["params.id"], stream).select("params.id")
        self.assertEqual(await q.sort("-params.id").aio.first(), {"id": "2"})
        self.assertEqual(await q.scan(id="2").aio.first(), {"id": "2"})

    async def test_validate_before_resolving(self):
        def fail(request):
            self.fail("An invalid query must not call the resolver")

        users = Resolver(["frontmatter.a.b", "frontmatter.b"], fail)
        with self.assertRaises(QueryError):
            users.select("frontmatter.*", "frontmatter.a.b").all()
        with self.assertRaises(TypeError):
            users.first(dict, decode=str)
        with self.assertRaises(TypeError):
            await users.aio.all(dict, decode=str)

    def test_empty_conditions(self):
        users = Resolver(["params.id"], lambda r: [{"params": {"id": "a"}}])
        fields = {}
        query = users.scan(**fields).filter(**fields).select("params.id")
        self.assertEqual(query.one(), {"id": "a"})

    def test_preparation(self):
        requests = []

        def fetch(request):
            requests.append(request)
            return [{"params": {"id": "42"}}]

        users = Resolver(["params.id", "params.team"], fetch, searches=True)
        with self.assertRaises(QueryError):
            users.filter(name="Alice").all()
        self.assertEqual(requests, [])
        q = (
            users.scan(id="42")
            .scan(team=exists(False))
            .search("Alice")
            .select("params.id")
        )
        self.assertEqual(q.first(), {"id": "42"})
        self.assertEqual(requests[-1].scan, {"id": "42", "team": {"exists": False}})
        self.assertEqual(requests[-1].search, "Alice")
        self.assertEqual(requests[-1].limit, 1)
        self.assertCountEqual(requests[-1].fields, ["params.id", "params.team"])
