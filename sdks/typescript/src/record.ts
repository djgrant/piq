/**
 * Reads a value by name. Every object inherits names such as `constructor`,
 * which count as missing. Other inherited names can be fields, such as the
 * getters of a class.
 */
export function readValue(values: Record<string, unknown>, name: string): unknown {
  return name in Object.prototype && !Object.hasOwn(values, name) ? undefined : values[name]
}

/** Splits a path such as `frontmatter.title`. The name can have dots too, as in the engine. */
export function splitPath(path: string): [namespace: string, name: string] {
  const dot = path.indexOf(".")
  return dot < 0 ? [path, ""] : [path.slice(0, dot), path.slice(dot + 1)]
}

/** Returns a record's values in a namespace, which are empty when it is missing. */
export function readNamespace(record: object, namespace: string): Record<string, unknown> {
  const values = (record as Record<string, unknown>)[namespace]
  return values && typeof values === "object" ? (values as Record<string, unknown>) : {}
}

/** Splits a query path once for repeated reads across records. */
export function compileField(path:string) {
  const [namespace,name]=splitPath(path)
  return (record:object)=>readValue(readNamespace(record,namespace),name)
}

/** Reads the value at a path, which is undefined when the record lacks it. */
export function readField(record: object, path: string): unknown {
  const [namespace, name] = splitPath(path)
  return readValue(readNamespace(record, namespace), name)
}

/**
 * Compiles a select into a function that copies only the selected values of a
 * record. A wildcard stands for all values that the record has in the namespace.
 */
export function compileSelect(select: readonly string[]): (record: object) => object {
  const paths = select.map(splitPath)
  return (record) => {
    const selected: Record<string, Record<string, unknown>> = {}
    for (const [namespace, name] of paths) {
      const values = readNamespace(record, namespace)
      if (name === "*") {
        selected[namespace] = { ...selected[namespace], ...values }
        continue
      }
      const value = readValue(values, name)
      if (value !== undefined) (selected[namespace] ??= {})[name] = value
    }
    return selected
  }
}
