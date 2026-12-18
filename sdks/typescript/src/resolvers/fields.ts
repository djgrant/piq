import type { FieldDescription, StandardSchema } from "../types.js"

type FieldDetails = Exclude<FieldDescription, string>

/** The parts of JSON Schema that field descriptions come from. */
interface JsonSchema {
  $ref?: string
  $defs?: Record<string, JsonSchema>
  type?: string | string[]
  description?: string
  anyOf?: JsonSchema[]
  properties?: Record<string, JsonSchema>
  required?: string[]
}

const TYPES: Record<string, FieldDetails["type"]> = {
  string: "string",
  number: "number",
  integer: "number",
  boolean: "boolean",
  array: "array",
  object: "object",
}

/**
 * Describes frontmatter fields, if the schema can be converted to JSON
 * Schema. Other schemas only give the names.
 *
 * @see https://standardschema.dev/json-schema
 */
export function describeFields(schema: StandardSchema, names: string[]): FieldDescription[] {
  const root = toJsonSchema(schema)
  if (!root?.properties) return names
  const { properties, required = [] } = root
  return names.map((name) => {
    const property = properties[name]
    if (!property) return name
    const type = findType(property, root)
    const description = findDescription(property, root)
    const details = {
      ...(type && { type }),
      ...(!required.includes(name) && { optional: true }),
      ...(description && { description }),
    }
    return Object.keys(details).length > 0 ? { name, ...details } : name
  })
}

function toJsonSchema(schema: StandardSchema): JsonSchema | undefined {
  const { jsonSchema } = schema["~standard"] as {
    jsonSchema?: { input(options: object): JsonSchema }
  }
  try {
    // The input is what documents contain, before defaults and transforms.
    // Without `unrepresentable`, Zod throws if any field is a date
    return jsonSchema?.input({
      target: "draft-2020-12",
      libraryOptions: { unrepresentable: "any" },
    })
  } catch {
    // Descriptions are optional, so they must not stop the config from loading
    return undefined
  }
}

/** Follows references, and leaves out null. */
function alternatives(schema: JsonSchema, root: JsonSchema, depth = 0): JsonSchema[] {
  // References can be circular
  if (depth > 8) return []
  const target = schema.$ref?.match(/^#\/\$defs\/(.+)$/)?.[1]
  const next = target ? [root.$defs?.[target] ?? {}] : schema.anyOf
  if (next) return next.flatMap((item) => alternatives(item, root, depth + 1))
  return schema.type === "null" ? [] : [schema]
}

function findType(schema: JsonSchema, root: JsonSchema): FieldDetails["type"] {
  const types = alternatives(schema, root)
    .flatMap(({ type }) => type ?? "unknown")
    .filter((type) => type !== "null")
    .map((type) => TYPES[type])
  return types.every((type) => type === types[0]) ? types[0] : undefined
}

function findDescription(schema: JsonSchema, root: JsonSchema): string | undefined {
  if (schema.description) return schema.description
  // `string().describe("...").nullable()` has the description on the string
  const [only, ...others] = alternatives(schema, root)
  return others.length === 0 ? only?.description : undefined
}
