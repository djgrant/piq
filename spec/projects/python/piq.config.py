from piqit import Collection, define_config

notes = Collection(
    base="content",
    path="{year}/{slug}.md",
    fields=[
        {"name": "title", "type": "string"},
        {"name": "status", "type": "string"},
        {"name": "priority", "type": "number", "description": "1 is the most urgent"},
        {"name": "summary", "type": "string", "optional": True},
        {"name": "tags", "type": "array", "optional": True},
    ],
)

config = define_config(notes=notes)
