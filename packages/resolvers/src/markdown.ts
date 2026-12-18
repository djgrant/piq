/**
 * Document parsing, for resolvers that get markdown from somewhere other than
 * the filesystem
 */

import { parseBody } from "@piqit/native"

export { DocumentError, parseFrontmatter } from "@piqit/native"

/**
 * Options for parsing markdown body.
 */
export interface BodyOptions {
  /** Include raw markdown text */
  raw?: boolean
  /** Include HTML conversion */
  html?: boolean
  /** Extract headings with depth and slugs */
  headings?: boolean
}

/**
 * A heading extracted from markdown.
 */
export interface Heading {
  /** Heading depth (1-6) */
  depth: number
  /** Heading text content */
  text: string
  /** URL-safe slug */
  slug: string
}

/**
 * Result of parsing markdown body.
 */
export interface BodyResult {
  /** Raw markdown text (if requested) */
  raw?: string
  /** HTML content (if requested) */
  html?: string
  /** Extracted headings (if requested) */
  headings?: Heading[]
}

/**
 * Type-level shape of body result based on options.
 */
export type BodyShape<T extends BodyOptions> = {
  [K in keyof T as T[K] extends true ? K : never]: K extends "raw"
    ? string
    : K extends "html"
      ? string
      : K extends "headings"
        ? Heading[]
        : never
}

/**
 * Parses a document's body.
 *
 * @param content - The document, with or without its frontmatter
 * @param options - The parts to return
 */
export function parseMarkdownBody<T extends BodyOptions>(content: string, options: T): BodyShape<T> {
  const parts = (["raw", "html", "headings"] as const).filter((part) => options[part])
  return parseBody(content, parts) as BodyShape<T>
}
