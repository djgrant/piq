/**
 * @piqit/resolvers - Resolver implementations for piq
 *
 * - fileMarkdown: queries markdown files with the Rust engine
 * - staticContent: queries data that is already in memory, in any runtime
 *
 * @packageDocumentation
 */

export { fileMarkdown } from "./file-markdown.js"
export type { FileMarkdownOptions, FileMarkdownResult } from "./file-markdown.js"

export { staticContent, staticResolver } from "./static.js"

export type { ExtractParams, PathParams } from "./path-params.js"

export { DocumentError, parseFrontmatter, parseMarkdownBody } from "./markdown.js"
export type { BodyOptions, BodyResult, BodyShape, Heading } from "./markdown.js"
